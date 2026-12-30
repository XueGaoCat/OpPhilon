//! QQ Bot OpenAPI. Both transports feed the same in-process account gate.
use super::{Hub, accounts};
use axum::Router;
use ring::hmac;
use serde::{Deserialize, Serialize};
use std::{io, path::PathBuf, sync::Arc};

mod api;
mod gateway;
#[cfg(test)]
mod tests;
mod webhook;

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    Webhook,
    /// Outbound gateway. Works without a public HTTPS callback, so it is the
    /// default for a portable AuthBot process.
    #[default]
    Websocket,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Group,
    Private,
    Both,
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct QqConfig {
    pub app_id: String,
    pub app_secret: String,
    pub transport: Transport,
    pub mode: Mode,
    pub groups: Vec<String>,
    pub identity_file: PathBuf,
    #[serde(flatten)]
    pub contact: crate::QqContact,
}

impl Default for QqConfig {
    fn default() -> Self {
        Self {
            app_id: String::new(),
            app_secret: String::new(),
            transport: Transport::Websocket,
            mode: Mode::Group,
            groups: Vec::new(),
            identity_file: "qq.identity".into(),
            contact: Default::default(),
        }
    }
}

pub(super) struct Bot {
    cfg: QqConfig,
    key: hmac::Key,
    api: api::Client,
    /// First-seen groups rejected by the whitelist, printed once so the owner
    /// can copy their group_openid into `qq.groups`.
    unknown_groups: std::sync::Mutex<Vec<String>>,
}

impl Bot {
    pub fn new(mut cfg: QqConfig) -> io::Result<Self> {
        cfg.contact.validate().map_err(io::Error::other)?;
        cfg.app_id = cfg.app_id.trim().to_owned();
        cfg.app_secret = cfg.app_secret.trim().to_owned();
        if cfg.app_id.is_empty()
            || !cfg.app_id.bytes().all(|b| b.is_ascii_digit())
            || cfg.app_secret.is_empty()
            || cfg.app_secret.chars().any(char::is_whitespace)
        {
            return Err(io::Error::other(
                "请在 server.json 的 qq 中填写 Bot 的 app_id 和 app_secret",
            ));
        }
        if cfg.identity_file.as_os_str().is_empty()
            || cfg.groups.iter().any(|g| g.trim().is_empty())
        {
            return Err(io::Error::other("QQ 身份文件路径或群白名单无效"));
        }
        cfg.groups.iter_mut().for_each(|g| *g = g.trim().to_owned());
        let identity = accounts::identity_file(&cfg.identity_file)?;
        let identity =
            decode_hex(&identity).ok_or_else(|| io::Error::other("无效的 QQ 身份密钥"))?;
        let key = hmac::Key::new(hmac::HMAC_SHA256, &identity);
        let api = api::Client::new(&cfg)?;
        Ok(Self {
            cfg,
            key,
            api,
            unknown_groups: Default::default(),
        })
    }

    pub fn attach(self, router: Router<Hub>, hub: Hub) -> (Router<Hub>, Option<gateway::Worker>) {
        let mode = match self.cfg.mode {
            Mode::Group => "仅群聊",
            Mode::Private => "仅私聊",
            Mode::Both => "群聊和私聊",
        };
        println!("QQ 验证    {mode}    限定群数 {}", self.cfg.groups.len());
        let bot = Arc::new(self);
        match bot.cfg.transport {
            Transport::Webhook => {
                println!("QQ 已启用    Webhook POST /v1/qq");
                (webhook::attach(router, bot, hub), None)
            }
            Transport::Websocket => {
                println!("QQ 已启用    正在连接官方 WebSocket 网关");
                (router, Some(gateway::start(bot, hub)))
            }
        }
    }

    fn tag(&self, kind: &str, value: &str) -> String {
        let text = format!("opphilon/v1\0{}\0{kind}\0{value}", self.cfg.app_id);
        hex(hmac::sign(&self.key, text.as_bytes()).as_ref())
    }

    fn dispatch(&self, hub: &Hub, kind: &str, data: serde_json::Value) -> Option<Reply> {
        let msg: Message = serde_json::from_value(data).ok()?;
        if msg.author.bot || msg.id.is_empty() || msg.message_type != 0 {
            return None;
        }
        let (user, group) = match kind {
            "GROUP_AT_MESSAGE_CREATE" | "GROUP_MESSAGE_CREATE" => {
                if self.cfg.mode == Mode::Private || msg.group_openid.is_empty() {
                    return None;
                }
                if !self.cfg.groups.is_empty() && !self.cfg.groups.contains(&msg.group_openid) {
                    let mut seen = self
                        .unknown_groups
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    if !seen.contains(&msg.group_openid) && seen.len() < 32 {
                        eprintln!(
                            "QQ 群 {} 不在 qq.groups 白名单中，可把该 group_openid 填入 groups",
                            msg.group_openid
                        );
                        seen.push(msg.group_openid.clone());
                    }
                    return None;
                }
                if kind == "GROUP_MESSAGE_CREATE"
                    && !msg.mentions.iter().any(|v| v.is_you && v.scope != "all")
                    && !msg
                        .content
                        .trim_start()
                        .starts_with(&format!("<@!{}>", self.cfg.app_id))
                {
                    return None;
                }
                (&msg.author.member_openid, Some(&msg.group_openid))
            }
            "C2C_MESSAGE_CREATE" if self.cfg.mode != Mode::Group => (&msg.author.user_openid, None),
            _ => return None,
        };
        if user.is_empty() {
            return None;
        }
        let mut text = msg.content.trim_start();
        if group.is_some() {
            // Full-group mode keeps mentions in the text. Strip any leading
            // mention (the bot itself or another member) before parsing.
            while let Some(rest) = text.strip_prefix("<@") {
                let Some((_, after)) = rest.split_once('>') else {
                    break;
                };
                text = after.trim_start();
            }
        }
        let (action, code) = command(text)?;
        let subject = self.tag(if group.is_some() { "member" } else { "c2c" }, user);
        let scope = group.map_or_else(|| self.tag("chat", "c2c"), |g| self.tag("group", g));
        let event = self.tag("event", &format!("{scope}\0{}", msg.id));
        let answer = accounts::dispatch(
            hub,
            &accounts::BotMessage {
                subject,
                scope,
                event,
                action,
                code,
            },
        );
        let content = match answer.status {
            "duplicate" => return None,
            "claimed" if group.is_some() => {
                "请回到自己的游戏查看四位确认数字，然后在本群 @我 直接发送这四位数字。".into()
            }
            "claimed" => "请回到自己的游戏查看四位确认数字，然后直接发送这四位数字。".into(),
            "approved" => "已确认登录，请返回游戏。".into(),
            "denied" => "已取消本次登录。".into(),
            "revoked" => "已撤销当前身份的全部登录。".into(),
            "status" if group.is_none() => {
                format!("UID  {}\n有效登录数  {}", answer.uid, answer.sessions)
            }
            "status" => format!("有效登录数  {}", answer.sessions),
            "pending" if group.is_some() => {
                "已有待确认登录，请先完成，或在本群 @我 发送「取消」。".into()
            }
            "pending" => "已有待确认登录，请先完成，或直接发送「取消」。".into(),
            "limited" => "操作过于频繁，请稍后重试。".into(),
            _ => "请求无效或已过期，请核对自己的游戏界面。".into(),
        };
        Some(Reply {
            target: group.unwrap_or(user).clone(),
            group: group.is_some(),
            id: msg.id,
            content,
        })
    }
}

struct Reply {
    target: String,
    group: bool,
    id: String,
    content: String,
}

#[derive(Deserialize)]
struct Event {
    op: u8,
    #[serde(default)]
    t: String,
    #[serde(default)]
    s: Option<u64>,
    #[serde(default)]
    d: serde_json::Value,
}

#[derive(Deserialize)]
struct Message {
    id: String,
    author: Author,
    #[serde(default)]
    content: String,
    #[serde(default)]
    group_openid: String,
    #[serde(default)]
    message_type: u32,
    #[serde(default)]
    mentions: Vec<Mention>,
}
#[derive(Deserialize)]
struct Author {
    #[serde(default)]
    bot: bool,
    #[serde(default)]
    user_openid: String,
    #[serde(default)]
    member_openid: String,
}
#[derive(Deserialize)]
struct Mention {
    #[serde(default)]
    is_you: bool,
    #[serde(default)]
    scope: String,
}

fn pairing_code(word: &str) -> Option<String> {
    let upper = word.to_ascii_uppercase();
    if !upper.is_ascii() {
        return None;
    }
    let code = if upper.len() == 9 && upper.as_bytes()[4] == b'-' {
        format!("{}{}", &upper[..4], &upper[5..])
    } else {
        upper
    };
    if code.len() == 8
        && code
            .bytes()
            .all(|b| b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789".contains(&b))
    {
        Some(code)
    } else {
        None
    }
}
fn pin_code(word: &str) -> Option<String> {
    (word.len() == 4 && word.bytes().all(|b| b.is_ascii_digit())).then(|| word.to_owned())
}
fn command(text: &str) -> Option<(String, String)> {
    let mut words = text.split_whitespace().collect::<Vec<_>>();
    if let Some(first) = words.first() {
        let verb = first.trim_start_matches(['/', '／', '%', '％', '!', '！']);
        // The /opphilon prefix remains accepted for older clients, but the
        // common verification flow is just "@bot <code>" and "@bot <pin>".
        if verb.eq_ignore_ascii_case("opphilon") || verb == "联机登录" {
            words.remove(0);
        }
    }
    let (action, code) = match words.as_slice() {
        [] => return None,
        [word] => {
            let lower = word.to_ascii_lowercase();
            match lower.as_str() {
                "取消" | "拒绝" | "cancel" | "deny" => ("deny", String::new()),
                "状态" | "设备" | "status" | "devices" => ("status", String::new()),
                "下线" | "撤销" | "logout" | "revoke" => ("revoke", String::new()),
                _ => {
                    if let Some(pin) = pin_code(word) {
                        ("confirm", pin)
                    } else {
                        ("claim", pairing_code(word)?)
                    }
                }
            }
        }
        [first, second] => {
            let lower = first.to_ascii_lowercase();
            match lower.as_str() {
                "确认" | "confirm" => ("confirm", pin_code(second)?),
                "绑定" | "登录" | "bind" | "login" => ("claim", pairing_code(second)?),
                _ => {
                    // Allow a pairing code pasted with a space instead of a dash.
                    if first.len() == 4 && second.len() == 4 {
                        ("claim", pairing_code(&format!("{first}{second}"))?)
                    } else {
                        return None;
                    }
                }
            }
        }
        _ => return None,
    };
    Some((action.into(), code))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}
fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}
