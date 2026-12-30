use super::*;
use crate::{PROTOCOL, Reply as GameReply, Request, server::Server};
use axum::{Json, http::HeaderMap, routing::post};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::{net::TcpListener, sync::mpsc, time::timeout};
use tokio_tungstenite::tungstenite::Message as Frame;

const SECRET: &str = "synthetic-qq-account";
const APP: &str = "1000000";

pub(super) fn config(dir: &std::path::Path) -> QqConfig {
    QqConfig {
        app_id: APP.into(),
        app_secret: SECRET.into(),
        groups: vec!["allowed".into(), "other".into()],
        identity_file: dir.join("qq.identity"),
        transport: Transport::Webhook,
        contact: crate::QqContact {
            group_number: "123456".into(),
            group_link: "https://qm.qq.com/q/test".into(),
            bot_name: "验证助手".into(),
        },
        ..Default::default()
    }
}

#[test]
fn parses_pairing_commands_without_prefix_and_keeps_legacy_form() {
    assert_eq!(
        command("ABCD-EFGH"),
        Some(("claim".into(), "ABCDEFGH".into()))
    );
    assert_eq!(
        command("abcd efgh"),
        Some(("claim".into(), "ABCDEFGH".into()))
    );
    assert_eq!(command("0032"), Some(("confirm".into(), "0032".into())));
    assert_eq!(
        command("确认 0032"),
        Some(("confirm".into(), "0032".into()))
    );
    assert_eq!(command("状态"), Some(("status".into(), String::new())));
    assert_eq!(command("取消"), Some(("deny".into(), String::new())));
    assert_eq!(command("下线"), Some(("revoke".into(), String::new())));
    // Older clients still send the /opphilon prefix.
    assert_eq!(
        command("/opphilon ABCD-EFGH"),
        Some(("claim".into(), "ABCDEFGH".into()))
    );
    assert_eq!(
        command("/opphilon 确认 0032"),
        Some(("confirm".into(), "0032".into()))
    );
    assert_eq!(
        command("联机登录 绑定 abcd-efgh"),
        Some(("claim".into(), "ABCDEFGH".into()))
    );
    assert!(command("确认 032").is_none());
    assert!(command("ABCD-EFGH 1234").is_none());
    assert!(command("hello").is_none());
    assert!(command("/opphilon").is_none());
}

#[test]
fn qq_callback_challenge_matches_published_sample() {
    let key = webhook::signing_key("DG5g3B4j9X2KOErG");
    let signature = key.sign(b"1725442341Arq0D5A61EgUu4OxUvOp");
    assert_eq!(
        hex(signature.as_ref()),
        "87befc99c42c651b3aac0278e71ada338433ae26fcb24307bdc5ad38c1adc2d01bcfcadc0842edac85e85205028a1132afe09280305f13aa6909ffc2d652c706"
    );
}

fn event(id: &str, user: &str, group: &str, command: &str) -> Value {
    json!({"op":0,"t":"GROUP_AT_MESSAGE_CREATE","d":{"id":id,"group_openid":group,
        "author":{"member_openid":user},"content":format!(" {command}")}})
}

#[tokio::test]
async fn webhook_and_game_share_the_same_login_and_revoke_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let api = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api_addr = api.local_addr().unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mock = Router::new()
        .route(
            "/app/getAppAccessToken",
            post(|Json(body): Json<Value>| async move {
                assert_eq!(body, json!({"appId":APP,"clientSecret":SECRET}));
                Json(json!({"access_token":"mock","expires_in":"7200"}))
            }),
        )
        .route(
            "/v2/groups/{id}/messages",
            post(
                move |headers: HeaderMap, Json(body): Json<Value>| async move {
                    assert_eq!(headers["authorization"], "QQBot mock");
                    tx.send(body).unwrap();
                    Json(json!({"id":"reply"}))
                },
            ),
        );
    tokio::spawn(async move { axum::serve(api, mock).await.unwrap() });
    let mut server = Server::bind("127.0.0.1:0".parse().unwrap(), dir.path())
        .unwrap()
        .qq(config(dir.path()))
        .unwrap();
    server.qq.as_mut().unwrap().api.base = format!("http://{api_addr}");
    let addr = server.addr();
    tokio::spawn(server.serve());
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/v1/room"))
        .await
        .unwrap();
    let start = Request::Enter {
        version: PROTOCOL,
        create: Some(crate::Mode::Host),
        code: "AUTH".into(),
        name: "Player".into(),
        avatar: 0,
        login: None,
    };
    ws.send(Frame::text(serde_json::to_string(&start).unwrap()))
        .await
        .unwrap();
    let read = |frame: Frame| serde_json::from_str::<GameReply>(frame.to_text().unwrap()).unwrap();
    let GameReply::Pair {
        code,
        confirmation: None,
        contact: Some(contact),
    } = read(ws.next().await.unwrap().unwrap())
    else {
        panic!("missing challenge")
    };
    assert_eq!(contact, config(dir.path()).contact);
    let client = reqwest::Client::new();
    let url = format!("http://{addr}/v1/qq");
    let key = webhook::signing_key(SECRET);
    let post_event = |data: Value, valid: bool| {
        let body = serde_json::to_string(&data).unwrap();
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .to_string();
        let signature = key.sign(format!("{ts}{body}").as_bytes());
        let signature = if valid {
            hex(signature.as_ref())
        } else {
            "00".repeat(64)
        };
        client
            .post(&url)
            .header("x-bot-appid", APP)
            .header("x-signature-timestamp", ts)
            .header("x-signature-ed25519", signature)
            .body(body)
            .send()
    };
    let first = event("1", "member", "allowed", &code);
    assert_eq!(
        post_event(first.clone(), false).await.unwrap().status(),
        401
    );
    assert_eq!(
        post_event(event("2", "member", "blocked", &code), true)
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(post_event(first.clone(), true).await.unwrap().status(), 200);
    assert_eq!(post_event(first, true).await.unwrap().status(), 200);
    let GameReply::Pair {
        confirmation: Some(pin),
        ..
    } = read(ws.next().await.unwrap().unwrap())
    else {
        panic!("missing PIN")
    };
    let message = timeout(Duration::from_secs(2), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(message["msg_id"], "1");
    assert!(!message["content"].as_str().unwrap().contains(&pin));
    // The confirmation step also works with only the four digits.
    let confirm = pin.clone();
    for (id, user, group) in [
        ("3", "stranger", "allowed"),
        ("4", "member", "other"),
        ("5", "member", "allowed"),
    ] {
        assert_eq!(
            post_event(event(id, user, group, &confirm), true)
                .await
                .unwrap()
                .status(),
            200
        );
    }
    let GameReply::Account { uid, login } = read(ws.next().await.unwrap().unwrap()) else {
        panic!("login missing")
    };
    assert!(uid.starts_with("OP") && crate::digest_ok(&login));
    assert!(matches!(
        read(ws.next().await.unwrap().unwrap()),
        GameReply::Welcome { .. }
    ));
    assert_eq!(
        post_event(event("6", "member", "allowed", "下线"), true)
            .await
            .unwrap()
            .status(),
        200
    );
    let closed = timeout(Duration::from_secs(2), async {
        while let Some(Ok(frame)) = ws.next().await {
            if matches!(read(frame), GameReply::Closed(_)) {
                return true;
            }
        }
        false
    })
    .await
    .unwrap();
    assert!(closed);
    let mut messages = vec![];
    for _ in 0..4 {
        messages.push(
            timeout(Duration::from_secs(2), rx.recv())
                .await
                .unwrap()
                .unwrap(),
        );
    }
    assert!(
        messages
            .iter()
            .all(|m| !m["content"].as_str().unwrap().contains(&login))
    );
    assert!(
        messages
            .iter()
            .any(|m| m["msg_id"] == "5" && m["content"].as_str().unwrap().contains("已确认"))
    );
    assert_eq!(
        messages
            .iter()
            .filter(|m| m["content"].as_str().unwrap().contains("无效"))
            .count(),
        2
    );
    assert!(rx.try_recv().is_err());
}
