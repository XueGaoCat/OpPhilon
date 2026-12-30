use super::{Bot, Event, Hub, decode_hex, hex};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use serde_json::json;
use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
struct Callback {
    bot: Arc<Bot>,
    hub: Hub,
    key: Arc<Ed25519KeyPair>,
}

pub(super) fn signing_key(secret: &str) -> Ed25519KeyPair {
    // QQ repeats the UTF-8 secret up to the 32-byte Ed25519 seed size.
    let mut seed = [0u8; 32];
    for (dest, src) in seed.iter_mut().zip(secret.bytes().cycle()) {
        *dest = src;
    }
    Ed25519KeyPair::from_seed_unchecked(&seed).expect("32-byte Ed25519 seed")
}

pub(super) fn attach(router: Router<Hub>, bot: Arc<Bot>, hub: Hub) -> Router<Hub> {
    let key = Arc::new(signing_key(&bot.cfg.app_secret));
    let callback = Callback { bot, hub, key };
    let route = Router::new()
        .route("/v1/qq", post(receive))
        .layer(DefaultBodyLimit::max(1024 * 1024))
        .with_state(callback);
    router.merge(route)
}

fn verified(key: &Ed25519KeyPair, headers: &HeaderMap, body: &[u8]) -> bool {
    let Some(timestamp) = headers
        .get("x-signature-timestamp")
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let Ok(seconds) = timestamp.parse::<u64>() else {
        return false;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    if now.abs_diff(seconds) > 300 {
        return false;
    }
    let Some(signature) = headers
        .get("x-signature-ed25519")
        .and_then(|v| v.to_str().ok())
        .filter(|v| v.len() == 128)
        .and_then(decode_hex)
    else {
        return false;
    };
    let mut signed = Vec::with_capacity(timestamp.len() + body.len());
    signed.extend_from_slice(timestamp.as_bytes());
    signed.extend_from_slice(body);
    UnparsedPublicKey::new(&ED25519, key.public_key().as_ref())
        .verify(&signed, &signature)
        .is_ok()
}

async fn receive(State(state): State<Callback>, headers: HeaderMap, body: Bytes) -> Response {
    let invalid = || StatusCode::UNAUTHORIZED.into_response();
    if headers
        .get("x-bot-appid")
        .is_some_and(|v| v.as_bytes() != state.bot.cfg.app_id.as_bytes())
    {
        return invalid();
    }
    let Ok(event) = serde_json::from_slice::<Event>(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    // Initial URL validation can be unsigned. It only returns the challenge
    // signature and never dispatches a player event.
    if event.op == 13 {
        if headers.contains_key("x-signature-ed25519") && !verified(&state.key, &headers, &body) {
            return invalid();
        }
        let Some(token) = event.d["plain_token"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
        else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let Some(ts) = event.d["event_ts"]
            .as_str()
            .filter(|v| !v.is_empty() && v.len() <= 20 && v.bytes().all(|b| b.is_ascii_digit()))
        else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let signature = state.key.sign(format!("{ts}{token}").as_bytes());
        return Json(json!({"plain_token":token,"signature":hex(signature.as_ref())}))
            .into_response();
    }
    if !verified(&state.key, &headers, &body) {
        return invalid();
    }
    match event.op {
        0 => {
            if let Some(reply) = state.bot.dispatch(&state.hub, &event.t, event.d) {
                state.bot.reply(reply);
            }
            Json(json!({"op":12,"d":0})).into_response()
        }
        1 => Json(json!({"op":11})).into_response(),
        _ => StatusCode::BAD_REQUEST.into_response(),
    }
}
