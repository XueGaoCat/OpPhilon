//! A socket never runs on the render thread. Only this worker sees reconnect
//! secrets; the game receives snapshots and file-transfer credentials.
use futures_util::{SinkExt, StreamExt};
use opphilon_room::*;
use std::{
    net::IpAddr,
    sync::mpsc,
    time::{Duration, Instant},
};
use tokio::{sync::mpsc as queue, time::timeout};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{Message, protocol::WebSocketConfig},
};

#[derive(Clone)]
pub(super) struct Endpoint {
    pub http: String,
    ws: String,
    /// The player explicitly chose plain HTTP for a public address. The UI
    /// asks for confirmation before using it.
    pub insecure: bool,
}
impl Endpoint {
    pub fn parse(input: &str) -> Result<Self, String> {
        let raw = input.trim().trim_end_matches('/');
        let defaulted = if raw.contains("://") {
            raw.into()
        } else {
            format!("http://{raw}")
        };
        let mut url = reqwest::Url::parse(&defaulted).map_err(|_| "服务器地址无效")?;
        if !matches!(url.scheme(), "https" | "http")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || url.host_str().is_none()
        {
            return Err("请使用 HTTP 或 HTTPS 服务器地址".into());
        }
        let hostname = url.host_str().unwrap_or("").trim_matches(['[', ']']);
        let local = hostname == "localhost"
            || hostname.ends_with(".local")
            || match hostname.parse::<IpAddr>() {
                Ok(IpAddr::V4(a)) => a.is_loopback() || a.is_private() || a.is_link_local(),
                Ok(IpAddr::V6(a)) => {
                    a.is_loopback() || a.is_unique_local() || a.is_unicast_link_local()
                }
                Err(_) => false,
            };
        if !raw.contains("://") {
            if !local {
                let _ = url.set_scheme("https");
            } else if url.port().is_none() {
                let _ = url.set_port(Some(PORT));
            }
        }
        let http = url.as_str().trim_end_matches('/').to_owned();
        let insecure = url.scheme() == "http" && !local;
        let ws = format!("{}/v1/room", http.replacen("http", "ws", 1));
        Ok(Self { http, ws, insecure })
    }
}
#[derive(Clone)]
pub(super) struct Access {
    pub endpoint: Endpoint,
    pub code: String,
    pub token: String,
}
pub(super) enum Event {
    Pair(String, Option<String>, Option<QqContact>),
    Account {
        origin: String,
        uid: String,
        login: String,
    },
    Welcome {
        room: Room,
        id: Id,
        access: Access,
        catalog: Vec<Pick>,
        history: Vec<LogEntry>,
        moderated: bool,
    },
    Log(Vec<LogEntry>),
    ChatRejected(String),
    State(Room),
    Clock {
        base: Instant,
        ms: u64,
        rtt: u64,
    },
    Error(String),
    Retry,
    Closed(String),
}
pub(super) struct Link {
    out: queue::UnboundedSender<Request>,
    events: mpsc::Receiver<Event>,
}
impl Link {
    pub fn open(endpoint: Endpoint, enter: Request) -> Result<Self, String> {
        let (out, rx) = queue::unbounded_channel();
        let (events_tx, events) = mpsc::channel();
        std::thread::Builder::new()
            .name("room-ws".into())
            .spawn(move || {
                match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt.block_on(worker(endpoint, enter, rx, &events_tx)),
                    Err(e) => {
                        let _ = events_tx.send(Event::Closed(e.to_string()));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { out, events })
    }
    pub fn poll(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }
    pub fn chat(&self, text: String) -> bool {
        self.out.send(Request::Chat(text)).is_ok()
    }
    pub fn act(&self, room: &Room, action: Action) {
        let _ = self.out.send(Request::Act {
            round: room.round,
            revision: room.revision,
            action,
        });
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.out.send(Request::Leave);
    }
}

type Wire =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;
async fn send(ws: &mut Wire, msg: Request) -> Result<(), ()> {
    let data = serde_json::to_string(&msg).map_err(|_| ())?;
    timeout(Duration::from_secs(3), ws.send(Message::text(data)))
        .await
        .map_err(|_| ())?
        .map_err(|_| ())
}
async fn worker(
    endpoint: Endpoint,
    mut hello: Request,
    mut cmds: queue::UnboundedReceiver<Request>,
    tx: &mpsc::Sender<Event>,
) {
    let origin = Instant::now();
    let mut lost = None;
    loop {
        if cmds.is_closed() {
            return;
        }
        let cfg = WebSocketConfig::default()
            .max_message_size(Some(2 * 1024 * 1024))
            .max_frame_size(Some(2 * 1024 * 1024));
        let connected = timeout(
            Duration::from_secs(6),
            connect_async_with_config(&endpoint.ws, Some(cfg), true),
        )
        .await;
        if let Ok(Ok((mut ws, _))) = connected {
            let sent = Instant::now();
            if send(&mut ws, hello.clone()).await.is_ok() {
                let mut ticker = tokio::time::interval(Duration::from_millis(1000));
                ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                let mut last = Instant::now();
                let mut joined = false;
                let mut samples = std::collections::VecDeque::new();
                loop {
                    tokio::select! {
                        cmd=cmds.recv()=>{
                            let Some(cmd)=cmd else{return;};
                            let leaving=matches!(cmd,Request::Leave);
                            if !joined&&!leaving{continue;}
                            let result=send(&mut ws,cmd).await;
                            if leaving{let _=ws.close(None).await;return;}
                            if result.is_err(){break;}
                        }
                        _=ticker.tick()=>{
                            if last.elapsed()>Duration::from_secs(6){break;}
                            if send(&mut ws,Request::Ping(origin.elapsed().as_millis() as u64)).await.is_err(){break;}
                        }
                        packet=ws.next()=>{
                            let msg=match packet{
                                Some(Ok(Message::Text(msg)))=>msg,
                                Some(Ok(Message::Ping(_)|Message::Pong(_)))=>continue,
                                _=>break,
                            };
                            last=Instant::now();
                            let Ok(reply)=serde_json::from_str::<Reply>(&msg) else{
                                let _=tx.send(Event::Closed("联机协议不匹配".into()));return;
                            };
                            let event=match reply{
                                Reply::Pair{code,confirmation,contact} if !joined=>{
                                    if code.len()!=8||!code.bytes().all(|b|b.is_ascii_alphanumeric())
                                        ||confirmation.as_ref().is_some_and(|v|v.len()!=4||!v.bytes().all(|b|b.is_ascii_digit())){
                                        let _=tx.send(Event::Closed("登录请求不符合协议".into()));return;
                                    }
                                    Event::Pair(code,confirmation,contact.filter(|c|c.validate().is_ok()&&!c.is_empty()))
                                }
                                Reply::Account{uid,login} if !joined&&digest_ok(&login)=>Event::Account{origin:endpoint.http.clone(),uid,login},
                                Reply::Account{..}|Reply::Pair{..}=>{let _=tx.send(Event::Closed("登录请求无效".into()));return;}
                                Reply::Welcome{id,token,room,catalog,now_ms,history,moderated}=>{
                                    if room.member(id).is_none()||room_code(&room.code).as_ref()!=Ok(&room.code)
                                        ||room.members.len()>MAX_PLAYERS||history.len()>HISTORY_LIMIT
                                        ||token.len()!=32||!token.bytes().all(|c|c.is_ascii_hexdigit())
                                        ||catalog.iter().any(|p|!p.valid()){
                                        let _=tx.send(Event::Closed("服务器返回了无效的房间".into()));return;
                                    }
                                    lost=None;
                                    joined=true;
                                    // Pairing time is human interaction, not network latency.
                                    let rtt=samples.iter().map(|&(ms,_,_)|ms).min().unwrap_or_else(||sent.elapsed().as_millis().min(500) as u64);
                                    let _=tx.send(Event::Clock{base:last,ms:now_ms+rtt/2,rtt});
                                    let code=room.code.clone();
                                    hello=Request::Resume{version:PROTOCOL,code:code.clone(),token:token.clone()};
                                    Event::Welcome{id,room,access:Access{endpoint:endpoint.clone(),token,code},catalog,history,moderated}
                                }
                                Reply::Log(entries)=>Event::Log(entries),
                                Reply::ChatRejected(reason)=>Event::ChatRejected(reason),
                                Reply::State(s)=>Event::State(s),
                                Reply::Rejected(e)=>Event::Error(e),
                                Reply::Closed(e)=>{let _=tx.send(Event::Closed(e));return;}
                                Reply::Pong{sent,now_ms}=>{
                                    let rtt=(origin.elapsed().as_millis() as u64).saturating_sub(sent);
                                    if samples.len()==8{samples.pop_front();}
                                    samples.push_back((rtt,last,now_ms+rtt/2));
                                    let &(_,base,ms)=samples.iter().min_by_key(|s|s.0).unwrap();
                                    Event::Clock{base,ms,rtt}
                                }
                            };
                            if tx.send(event).is_err(){return;}
                        }
                    }
                }
            }
        }
        if !matches!(hello, Request::Resume { .. }) {
            let _ = tx.send(Event::Closed("连接失败，请检查服务器地址和端口".into()));
            return;
        }
        if lost.is_none() {
            lost = Some(Instant::now());
            let _ = tx.send(Event::Retry);
        }
        if lost.is_some_and(|t| t.elapsed() >= Duration::from_secs(15)) {
            let _ = tx.send(Event::Closed("连接超时，请重新加入房间".into()));
            return;
        }
        tokio::time::sleep(Duration::from_millis(450)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        let lan = Endpoint::parse(" 192.168.0.7 ").unwrap();
        assert_eq!(lan.ws, "ws://192.168.0.7:19790/v1/room");
        assert!(!lan.insecure);
        let https = Endpoint::parse("https://play.example.net/phi/").unwrap();
        assert_eq!(https.ws, "wss://play.example.net/phi/v1/room");
        assert!(!https.insecure);
        // A public bare address still upgrades to HTTPS automatically.
        let bare = Endpoint::parse("play.example.net").unwrap();
        assert_eq!(bare.ws, "wss://play.example.net/v1/room");
        assert!(!bare.insecure);
        // Explicit public HTTP is allowed, but marked so the UI can warn.
        let warning = Endpoint::parse("http://play.example.net/phi/").unwrap();
        assert_eq!(warning.ws, "ws://play.example.net/phi/v1/room");
        assert!(warning.insecure);
        assert!(!Endpoint::parse("http://192.168.0.7").unwrap().insecure);
        assert!(Endpoint::parse("https://friend@example.org").is_err());
        assert!(Endpoint::parse("file:///test").is_err());
    }
}
