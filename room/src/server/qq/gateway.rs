use super::{Bot, Event, Hub};
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use std::{sync::Arc, time::Duration};
use tokio::time::{Instant, timeout};
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub(in crate::server) struct Worker(tokio::task::JoinHandle<()>);
impl Drop for Worker {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::Server;
    use axum::{Json, Router, routing::post};
    use serde_json::Value;
    use tokio_tungstenite::{WebSocketStream, tungstenite::protocol::Role};

    #[tokio::test]
    async fn gateway_identifies_heartbeats_and_resumes() {
        let dir = tempfile::tempdir().unwrap();
        let mut server = Server::bind("127.0.0.1:0".parse().unwrap(), dir.path())
            .unwrap()
            .qq(super::super::tests::config(dir.path()))
            .unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut bot = server.qq.take().unwrap();
        bot.api.base = format!("http://{}", listener.local_addr().unwrap());
        let api = Router::new().route(
            "/app/getAppAccessToken",
            post(|| async { Json(json!({"access_token":"token","expires_in":7200})) }),
        );
        tokio::spawn(async move { axum::serve(listener, api).await.unwrap() });
        let bot = Arc::new(bot);
        let mut state = Session::default();
        for resume in [false, true] {
            let (a, b) = tokio::io::duplex(8192);
            let mut client = WebSocketStream::from_raw_socket(a, Role::Client, None).await;
            let mut mock = WebSocketStream::from_raw_socket(b, Role::Server, None).await;
            let peer = async {
                mock.send(Message::text(
                    r#"{"op":10,"d":{"heartbeat_interval":45000}}"#,
                ))
                .await
                .unwrap();
                let hello: Value =
                    serde_json::from_str(mock.next().await.unwrap().unwrap().to_text().unwrap())
                        .unwrap();
                assert_eq!(hello["d"]["token"], "QQBot token");
                if resume {
                    assert_eq!(hello["op"], 6);
                    assert_eq!(hello["d"]["seq"], 3);
                    assert_eq!(hello["d"]["session_id"], "test-session");
                } else {
                    assert_eq!(hello["op"], 2);
                    assert_eq!(hello["d"]["intents"], 1 << 25);
                }
                let ready = if resume { "RESUMED" } else { "READY" };
                mock.send(Message::text(
                    json!({"op":0,"s":3,"t":ready,"d":{"session_id":"test-session"}}).to_string(),
                ))
                .await
                .unwrap();
                mock.send(Message::text(r#"{"op":1}"#)).await.unwrap();
                let ping: Value =
                    serde_json::from_str(mock.next().await.unwrap().unwrap().to_text().unwrap())
                        .unwrap();
                assert_eq!(ping, json!({"op":1,"d":3}));
                mock.send(Message::text(r#"{"op":7}"#)).await.unwrap();
            };
            let work = async {
                let (result, ()) =
                    tokio::join!(exchange(&bot, &server.hub, &mut state, &mut client), peer);
                assert_eq!(result, Err("网关要求重连"));
            };
            timeout(Duration::from_secs(4), work).await.unwrap();
        }
    }
}

#[derive(Default)]
struct Session {
    id: String,
    seq: Option<u64>,
    connected: bool,
}

pub(super) fn start(bot: Arc<Bot>, hub: Hub) -> Worker {
    Worker(tokio::spawn(async move {
        let mut session = Session::default();
        let mut delay = 2;
        loop {
            session.connected = false;
            let result = connect(&bot, &hub, &mut session).await;
            if session.connected {
                delay = 2;
            }
            if let Err(err) = result {
                eprintln!("QQ 网关    {err}，{delay} 秒后重连");
            }
            tokio::time::sleep(Duration::from_secs(delay)).await;
            delay = (delay * 2).min(60);
        }
    }))
}

async fn connect(bot: &Arc<Bot>, hub: &Hub, session: &mut Session) -> Result<(), &'static str> {
    let url = bot.api.gateway().await?;
    let (mut socket, _) = timeout(Duration::from_secs(15), connect_async(url.as_str()))
        .await
        .map_err(|_| "连接超时")?
        .map_err(|_| "无法连接 QQ 网关")?;
    exchange(bot, hub, session, &mut socket).await
}

async fn exchange<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    bot: &Arc<Bot>,
    hub: &Hub,
    session: &mut Session,
    socket: &mut tokio_tungstenite::WebSocketStream<S>,
) -> Result<(), &'static str> {
    let Some(Ok(Message::Text(text))) = timeout(Duration::from_secs(20), socket.next())
        .await
        .map_err(|_| "等待网关握手超时")?
    else {
        return Err("网关握手失败");
    };
    let hello: Event = serde_json::from_str(&text).map_err(|_| "网关握手格式错误")?;
    if hello.op != 10 {
        return Err("网关未发送 Hello");
    }
    let interval = Duration::from_millis(
        hello.d["heartbeat_interval"]
            .as_u64()
            .unwrap_or(45000)
            .clamp(1000, 120000),
    );
    let token = format!("QQBot {}", bot.api.token().await?);
    let auth = if let Some(seq) = session.seq.filter(|_| !session.id.is_empty()) {
        json!({"op":6,"d":{"token":token,"session_id":session.id,"seq":seq}})
    } else {
        json!({"op":2,"d":{"token":token,"intents":1u32<<25,"shard":[0,1],
            "properties":{"$os":std::env::consts::OS,"$browser":"OpPhilon","$device":"AuthBot"}}})
    };
    socket
        .send(Message::Text(auth.to_string().into()))
        .await
        .map_err(|_| "网关鉴权发送失败")?;
    let mut beat = tokio::time::interval_at(Instant::now() + interval, interval);
    let mut last = Instant::now();
    loop {
        tokio::select! {
            _=beat.tick()=>{
                if last.elapsed()>interval*2+Duration::from_secs(5){return Err("心跳超时");}
                let ping=json!({"op":1,"d":session.seq});
                socket.send(Message::Text(ping.to_string().into())).await.map_err(|_|"心跳发送失败")?;
            }
            packet=socket.next()=>{
                let Some(Ok(packet))=packet else {return Err("网关断开");};
                last=Instant::now();
                let text=match packet{
                    Message::Text(s)=>s,
                    Message::Close(frame)=>{
                        if let Some(frame)=frame {
                            let code=u16::from(frame.code);
                            if matches!(code,4006..=4008){*session=Session::default();}
                            if matches!(code,4001|4002|4010..=4014|4914|4915){
                                *session=Session::default();
                                return Err("网关拒绝连接，请核对事件订阅权限");
                            }
                        }
                        return Err("网关已关闭");
                    }
                    _=>continue,
                };
                let Ok(event)=serde_json::from_str::<Event>(&text) else {continue;};
                if let Some(seq)=event.s {session.seq=Some(seq);}
                match event.op {
                    0 if event.t=="READY" || event.t=="RESUMED"=>{
                        if let Some(id)=event.d["session_id"].as_str(){session.id=id.into();}
                        session.connected=true;
                        println!("QQ 网关已就绪");
                    }
                    0 if session.connected=>{
                        if let Some(reply)=bot.dispatch(hub,&event.t,event.d){bot.reply(reply);}
                    }
                    1=>{
                        let ping=json!({"op":1,"d":session.seq});
                        socket.send(Message::Text(ping.to_string().into())).await.map_err(|_|"心跳发送失败")?;
                    }
                    7=>return Err("网关要求重连"),
                    9=>{*session=Session::default();return Err("会话已失效");}
                    _=>{}
                }
            }
        }
    }
}
