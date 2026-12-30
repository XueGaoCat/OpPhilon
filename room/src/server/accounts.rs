//! Optional account gate. The Bot endpoint is a separate loopback listener.
//! The game that opened the WebSocket is the sole recipient of login credentials.
use super::*;
use axum::{body::Bytes, extract::DefaultBodyLimit, routing::post};
use rand::Rng;
use std::{fs, io::Write, net::IpAddr};
use tokio::sync::watch;

const PAIR_TTL: u64 = 180_000;
const SESSION_TTL: u64 = 8 * 3600_000;
const DAY: u64 = 24 * 3600_000;
fn secret() -> String {
    format!(
        "{:032x}{:032x}",
        rand::random::<u128>(),
        rand::random::<u128>()
    )
}
fn code() -> String {
    const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    (0..8)
        .map(|_| LETTERS[rand::rng().random_range(0..LETTERS.len())] as char)
        .collect()
}
fn uid(subject: &str) -> String {
    format!("OP{}", &subject[..16].to_ascii_uppercase())
}

#[derive(Clone)]
pub(super) enum Step {
    Waiting,
    Claimed(String),
    Confirmed(String),
    Denied,
}
struct Pending {
    expires: u64,
    claimant: Option<(String, String)>,
    pin: String,
    tries: u8,
    tx: watch::Sender<Step>,
}
struct Grant {
    subject: String,
    expires: u64,
}
#[derive(Default)]
struct Meter {
    start: u64,
    value: u64,
}
impl Meter {
    fn take(&mut self, amount: u64, limit: u64, window: u64, now: u64) -> bool {
        if now >= self.start + window {
            self.start = now;
            self.value = 0;
        }
        if amount > limit.saturating_sub(self.value) {
            return false;
        }
        self.value += amount;
        true
    }
}
#[derive(Default)]
struct Quota {
    creations: Meter,
    uploads: Meter,
    downloads: Meter,
    bot: Meter,
}
#[derive(Default)]
struct Database {
    pending: HashMap<String, Pending>,
    grants: HashMap<String, Grant>,
    events: HashMap<String, u64>,
    budgets: HashMap<String, Quota>,
    requests: HashMap<IpAddr, Meter>,
}
pub(super) struct Accounts {
    secret: String,
    db: Mutex<Database>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BotMessage {
    pub subject: String,
    pub scope: String,
    pub event: String,
    pub action: String,
    pub code: String,
}
#[derive(Serialize)]
pub(super) struct Answer {
    pub status: &'static str,
    pub uid: String,
    pub sessions: usize,
}
impl Answer {
    fn plain(status: &'static str) -> Self {
        Self {
            status,
            uid: String::new(),
            sessions: 0,
        }
    }
}
impl Accounts {
    #[cfg(feature = "qq")]
    pub fn embedded() -> Self {
        Self {
            secret: secret(),
            db: Default::default(),
        }
    }
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            secret: identity_file(path)?,
            db: Default::default(),
        })
    }
}

pub(super) fn identity_file(path: &Path) -> io::Result<String> {
    if path.is_symlink() {
        return Err(io::Error::other("不能使用符号链接作为联机密钥文件"));
    }
    let secret = if path.exists() {
        let s = fs::read_to_string(path)?.trim().to_ascii_lowercase();
        if !digest_ok(&s) {
            return Err(io::Error::other("无效的联机密钥，需 64 位十六进制文本"));
        }
        s
    } else {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let s = secret();
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        writeln!(opts.open(path)?, "{s}")?;
        s
    };
    Ok(secret)
}

impl Accounts {
    fn db(&self) -> std::sync::MutexGuard<'_, Database> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn cleanup(&self, now: u64) {
        let mut db = self.db();
        db.grants.retain(|_, g| g.expires > now);
        db.events.retain(|_, t| *t > now);
        db.pending
            .retain(|_, p| p.expires > now && p.tx.receiver_count() > 0);
        db.requests.retain(|_, v| v.start + 60_000 > now);
        db.budgets.retain(|_, v| {
            v.creations
                .start
                .max(v.uploads.start)
                .max(v.downloads.start)
                .max(v.bot.start)
                + DAY
                > now
        });
    }
    pub fn challenge(
        &self,
        ip: IpAddr,
        now: u64,
    ) -> Result<(String, watch::Receiver<Step>), String> {
        let mut db = self.db();
        if db.pending.len() >= 256 || !db.requests.entry(ip).or_default().take(1, 10, 60_000, now) {
            return Err("登录请求过多，请稍后重试".into());
        }
        let mut key = code();
        while db.pending.contains_key(&key) {
            key = code();
        }
        let (tx, rx) = watch::channel(Step::Waiting);
        db.pending.insert(
            key.clone(),
            Pending {
                expires: now + PAIR_TTL,
                claimant: None,
                pin: format!("{:04}", rand::rng().random_range(0..10000)),
                tries: 0,
                tx,
            },
        );
        Ok((key, rx))
    }
    pub fn account(&self, token: &str, now: u64) -> Option<String> {
        self.db()
            .grants
            .get(token)
            .filter(|g| g.expires > now)
            .map(|g| g.subject.clone())
    }
    pub fn charge_room(&self, sub: &str, now: u64) -> bool {
        self.db()
            .budgets
            .entry(sub.into())
            .or_default()
            .creations
            .take(1, 3, 600_000, now)
    }
    pub fn charge_file(&self, sub: &str, upload: bool, len: u64, now: u64) -> bool {
        let mut db = self.db();
        let quota = db.budgets.entry(sub.into()).or_default();
        if upload {
            quota.uploads.take(len, 512 << 20, DAY, now)
        } else {
            quota.downloads.take(len, 2048 << 20, DAY, now)
        }
    }
    fn process(&self, msg: &BotMessage, now: u64) -> Answer {
        let mut db = self.db();
        let invalid = || Answer::plain("invalid");
        if !digest_ok(&msg.subject)
            || !digest_ok(&msg.scope)
            || !digest_ok(&msg.event)
            || msg.code.len() > 8
        {
            return invalid();
        }
        if db.events.contains_key(&msg.event) {
            return Answer::plain("duplicate");
        }
        if !db
            .budgets
            .entry(msg.subject.clone())
            .or_default()
            .bot
            .take(1, 15, 60_000, now)
        {
            return Answer::plain("limited");
        }
        db.events.insert(msg.event.clone(), now + 600_000);
        let who = (&msg.subject, &msg.scope);
        let pending = db
            .pending
            .iter()
            .find(|(_, p)| {
                p.expires > now
                    && p.tx.receiver_count() > 0
                    && p.claimant
                        .as_ref()
                        .is_some_and(|(sub, scope)| (sub, scope) == who)
            })
            .map(|(key, _)| key.clone());
        match msg.action.as_str() {
            "claim" => {
                if pending.as_ref().is_some_and(|k| k != &msg.code) {
                    return Answer::plain("pending");
                }
                let Some(p) = db.pending.get_mut(&msg.code) else {
                    return invalid();
                };
                if p.expires <= now
                    || p.tx.receiver_count() == 0
                    || p.claimant.as_ref().is_some_and(|(s, g)| (s, g) != who)
                {
                    return invalid();
                }
                p.claimant = Some((msg.subject.clone(), msg.scope.clone()));
                p.tx.send_replace(Step::Claimed(p.pin.clone()));
                Answer::plain("claimed")
            }
            "confirm" | "deny" => {
                let Some(key) = pending else {
                    return invalid();
                };
                let p = db.pending.get_mut(&key).unwrap();
                if msg.action == "confirm" && msg.code != p.pin {
                    p.tries += 1;
                    if p.tries >= 5 {
                        db.pending
                            .remove(&key)
                            .unwrap()
                            .tx
                            .send_replace(Step::Denied);
                    }
                    return invalid();
                }
                let p = db.pending.remove(&key).unwrap();
                if msg.action == "deny" {
                    p.tx.send_replace(Step::Denied);
                    return Answer::plain("denied");
                }
                let token = secret();
                if p.tx.send(Step::Confirmed(token.clone())).is_err() {
                    return invalid();
                }
                db.grants.insert(
                    token,
                    Grant {
                        subject: msg.subject.clone(),
                        expires: now + SESSION_TTL,
                    },
                );
                Answer::plain("approved")
            }
            "status" => Answer {
                status: "status",
                uid: uid(&msg.subject),
                sessions: db
                    .grants
                    .values()
                    .filter(|g| g.subject == msg.subject && g.expires > now)
                    .count(),
            },
            "revoke" => {
                db.grants.retain(|_, g| g.subject != msg.subject);
                db.pending.retain(|_, p| {
                    if p.claimant
                        .as_ref()
                        .is_some_and(|(sub, _)| *sub == msg.subject)
                    {
                        p.tx.send_replace(Step::Denied);
                        false
                    } else {
                        true
                    }
                });
                Answer::plain("revoked")
            }
            _ => invalid(),
        }
    }
    pub fn public_uid(&self, token: &str, now: u64) -> Option<String> {
        self.account(token, now).map(|s| uid(&s))
    }
}
async fn bot(
    State(hub): State<Hub>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, StatusCode> {
    let auth = hub.accounts.as_ref().ok_or(StatusCode::NOT_FOUND)?;
    let Some(bearer) = headers
        .get("authorization")
        .and_then(|s| s.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
    else {
        return Err(StatusCode::UNAUTHORIZED);
    };
    use subtle::ConstantTimeEq;
    if headers.contains_key("origin")
        || !bool::from(auth.secret.as_bytes().ct_eq(bearer.as_bytes()))
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let msg: BotMessage = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let mut reply = dispatch(&hub, &msg);
    if reply.status == "duplicate" {
        reply.status = "invalid";
    }
    Ok((
        [
            ("content-type", "application/json"),
            ("cache-control", "no-store"),
        ],
        serde_json::to_string(&reply).unwrap(),
    )
        .into_response())
}

pub(super) fn dispatch(hub: &Hub, msg: &BotMessage) -> Answer {
    let Some(auth) = &hub.accounts else {
        return Answer::plain("invalid");
    };
    let reply = auth.process(msg, hub.now());
    if reply.status == "revoked" {
        hub.lock().retain(|_, live| {
            let ids = live
                .seats
                .iter()
                .filter(|(_, s)| s.subject.as_ref() == Some(&msg.subject))
                .map(|(&id, _)| id)
                .collect::<Vec<_>>();
            for id in ids {
                live.remove(id, hub.now());
                live.notify();
            }
            !live.seats.is_empty()
        });
    }
    reply
}
pub(super) async fn serve(listener: Option<std::net::TcpListener>, hub: Hub) -> io::Result<()> {
    let Some(listener) = listener else {
        return std::future::pending().await;
    };
    let app = Router::new()
        .route("/v1/bot", post(bot))
        .layer(DefaultBodyLimit::max(2048))
        .with_state(hub);
    axum::serve(tokio::net::TcpListener::from_std(listener)?, app).await
}
