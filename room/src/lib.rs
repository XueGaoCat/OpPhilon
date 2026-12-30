//! Wire types shared by the game and the headless room service.
#[cfg(feature = "server")]
pub mod server;

use serde::{Deserialize, Serialize};

pub const PROTOCOL: u16 = 2;
pub const PORT: u16 = 19790;
pub const MAX_PACKAGE: u64 = 192 * 1024 * 1024;
pub const MAX_PLAYERS: usize = 4;
pub type Id = u32;
pub const HISTORY_LIMIT: usize = 120;
pub const CHAT_LIMIT: usize = 128;

/// Names come from authenticated room seats. Clients submit only plain text.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum LogKind {
    Notice,
    Round,
    Result,
    Chat { from: Id, name: String },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LogEntry {
    pub seq: u64,
    /// Seconds since the room was opened, independent of device clocks.
    pub second: u64,
    pub kind: LogKind,
    pub text: String,
}
pub fn printable(c: char) -> bool {
    !c.is_control()
        && !matches!(c,'\u{061c}'|'\u{200b}'|'\u{200e}'|'\u{200f}'|'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}')
}

pub fn room_code(raw: &str) -> Result<String, String> {
    let code = raw
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    if !(4..=12).contains(&code.len())
        || !code
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        Err("房间码需为 4–12 位字母、数字、短横线或下划线".into())
    } else {
        Ok(code)
    }
}
pub fn digest_ok(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Host,
    Rotate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    /// A content-addressed package in the server's permanent library.
    Server(String),
    /// Catalog entries have an empty hash. The server builds just this
    /// difficulty and fills the archive digest before publishing the pick.
    Pack {
        song: String,
        chart: String,
        branch: Option<u8>,
        hash: String,
    },
    Phira(u32),
    /// A private, immutable upload. Its URL is never sent in a room snapshot.
    Custom(String),
    /// Only existing installations can satisfy these, never uploaded.
    Local {
        song: String,
        chart: String,
        branch: Option<u8>,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    pub source: Source,
    pub title: String,
    pub composer: String,
    pub difficulty: String,
    pub level: f32,
    pub bytes: u64,
    /// Exact gameplay digest, independent of package name, cover and ZIP encoding.
    pub fingerprint: String,
}
impl Pick {
    pub fn valid(&self) -> bool {
        !self.title.trim().is_empty()
            && self.title.len() <= 512
            && self.composer.len() <= 512
            && self.difficulty.len() <= 64
            && self.level.is_finite()
            && (0.0..=100.).contains(&self.level)
            && self.bytes <= MAX_PACKAGE
            && [&self.title, &self.composer, &self.difficulty]
                .iter()
                .all(|s| !s.chars().any(char::is_control))
            && match &self.source {
                Source::Server(hash) => digest_ok(hash),
                Source::Pack {
                    song,
                    chart,
                    branch,
                    hash,
                } => {
                    !song.is_empty()
                        && song.len() <= 512
                        && !chart.is_empty()
                        && chart.len() <= 96
                        && branch.is_none_or(|n| n < 6)
                        && (hash.is_empty() || digest_ok(hash) && digest_ok(&self.fingerprint))
                }
                Source::Custom(hash) => {
                    digest_ok(hash) && self.bytes > 0 && digest_ok(&self.fingerprint)
                }
                Source::Phira(id) => {
                    *id != 0 && *id <= i32::MAX as u32 && digest_ok(&self.fingerprint)
                }
                Source::Local {
                    song,
                    chart,
                    branch,
                } => {
                    !song.is_empty()
                        && song.len() <= 512
                        && !chart.is_empty()
                        && chart.len() <= 96
                        && branch.is_none_or(|b| b < 6)
                        && digest_ok(&self.fingerprint)
                }
            }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Score {
    pub perfect: u32,
    pub good: u32,
    pub bad: u32,
    pub miss: u32,
    pub max_combo: u32,
}
impl Score {
    pub fn judged(self) -> u64 {
        u64::from(self.perfect) + u64::from(self.good) + u64::from(self.bad) + u64::from(self.miss)
    }
    fn weighted(self) -> u64 {
        u64::from(self.perfect) * 100 + 65 * u64::from(self.good)
    }
    pub fn accuracy(self) -> f64 {
        if self.judged() == 0 {
            1.
        } else {
            self.weighted() as f64 / (100. * self.judged() as f64)
        }
    }
    pub fn points(self, notes: u32) -> u32 {
        if notes == 0 {
            return 0;
        }
        let value = f64::from(self.perfect) + 0.65 * f64::from(self.good);
        ((900_000. * value + 100_000. * f64::from(self.max_combo)) / f64::from(notes)).round()
            as u32
    }
    pub fn valid(self, notes: u32, done: bool) -> bool {
        let total = self.judged();
        let hits = u64::from(self.perfect) + u64::from(self.good);
        let misses = u64::from(self.bad) + u64::from(self.miss);
        notes > 0
            && total <= u64::from(notes)
            && (!done || total == u64::from(notes))
            && u64::from(self.max_combo) <= hits
            && u64::from(self.max_combo) >= hits.div_ceil(misses + 1)
    }
    pub fn rank_key(self, notes: u32) -> (u32, u64, u32) {
        (self.points(notes), self.weighted(), self.max_combo)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    #[default]
    Idle,
    Missing,
    Downloading(u8),
    Loading,
    Ready,
    Rest,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Member {
    pub id: Id,
    pub name: String,
    pub avatar: u32,
    pub online: bool,
    pub status: Status,
    pub playing: bool,
    pub finished: bool,
    pub dnf: bool,
    pub score: Score,
    pub elapsed_ms: u32,
}
impl Member {
    pub fn available(&self) -> bool {
        self.online && self.status != Status::Rest
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Upload {
    pub id: u64,
    pub by: Id,
    pub percent: u8,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    #[default]
    Lobby,
    Playing {
        start_ms: u64,
    },
    Results,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Room {
    pub code: String,
    pub host: Id,
    pub mode: Mode,
    pub picker: Id,
    pub members: Vec<Member>,
    pub revision: u64,
    pub round: u64,
    pub phase: Phase,
    pub pick: Option<Pick>,
    pub notes: u32,
    pub upload: Option<Upload>,
    pub proposal: Option<(Id, Pick)>,
}
impl Room {
    pub fn member(&self, id: Id) -> Option<&Member> {
        self.members.iter().find(|p| p.id == id)
    }
    pub fn name(&self, id: Id) -> &str {
        self.member(id).map_or("—", |m| m.name.as_str())
    }
    pub fn ready(&self) -> bool {
        self.pick.is_some()
            && self.upload.is_none()
            && self.notes > 0
            && self.members.iter().filter(|m| m.available()).count() >= 2
            && self
                .members
                .iter()
                .filter(|m| m.status != Status::Rest)
                .all(|m| m.online && m.status == Status::Ready)
    }
    pub fn ranked(&self) -> Vec<&Member> {
        let mut rows = self
            .members
            .iter()
            .filter(|m| m.playing)
            .collect::<Vec<_>>();
        rows.sort_by_key(|p| std::cmp::Reverse((p.finished, !p.dnf, p.score.rank_key(self.notes))));
        rows
    }
    pub fn rank(&self, id: Id) -> Option<usize> {
        let p = self.member(id).filter(|p| p.finished)?;
        Some(
            1 + self
                .members
                .iter()
                .filter(|other| {
                    other.finished
                        && other.score.rank_key(self.notes) > p.score.rank_key(self.notes)
                })
                .count(),
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Action {
    Choose(Pick),
    Propose(Pick),
    Decline,
    Upload(Pick),
    CancelUpload,
    Mode(Mode),
    Transfer(Id),
    Pass,
    Status(Status),
    Ready {
        fingerprint: String,
        notes: u32,
        length_ms: u32,
    },
    Start,
    Progress {
        elapsed_ms: u32,
        score: Score,
    },
    Finish(Score),
    Forfeit,
    Back,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Request {
    Enter {
        version: u16,
        create: Option<Mode>,
        code: String,
        name: String,
        avatar: u32,
        #[serde(default)]
        login: Option<String>,
    },
    Resume {
        version: u16,
        code: String,
        token: String,
    },
    Act {
        revision: u64,
        round: u64,
        action: Action,
    },
    Chat(String),
    Ping(u64),
    Leave,
}
/// Public information shown only on the QQ pairing screen.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct QqContact {
    pub group_number: String,
    pub group_link: String,
    pub bot_name: String,
}
impl QqContact {
    pub fn is_empty(&self) -> bool {
        self.group_number.is_empty() && self.group_link.is_empty() && self.bot_name.is_empty()
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.group_number.len() > 20 || !self.group_number.bytes().all(|b| b.is_ascii_digit()) {
            return Err("QQ群号只能填写数字，最多 20 位");
        }
        if self.bot_name.chars().count() > 40 || !self.bot_name.chars().all(printable) {
            return Err("群内 Bot 名称最多 40 个可显示字符");
        }
        if !self.group_link.is_empty() {
            let suffix = self.group_link.strip_prefix("https://qm.qq.com")
                .ok_or("QQ群链接必须以 https://qm.qq.com 开头")?;
            // End the authority here. A lookalike host, userinfo, port or
            // backslash must never turn the displayed URL into another site.
            if (!suffix.is_empty() && !suffix.starts_with(['/', '?', '#']))
                || self.group_link.len() > 2048
                || self.group_link.chars().any(|c| c.is_whitespace() || !printable(c) || c == '\\')
            {
                return Err("QQ群链接必须是 https://qm.qq.com 的有效地址");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn qq_contact_rejects_lookalikes_and_preserves_legacy_pairing() {
    for url in ["http://qm.qq.com/q/test", "https://qm.qq.com.example.org",
        "https://qm.qq.com@other.test", "https://qm.qq.com\\@other.test",
        "https://qm.qq.com:8080/", "https://qm.qq.com/\n"] {
        assert!(QqContact {group_link:url.into(),..Default::default()}.validate().is_err());
    }
    let legacy = r#"{"Pair":{"code":"ABCDEFGH","confirmation":null}}"#;
    let pair:Reply=serde_json::from_str(legacy).unwrap();
    assert!(matches!(pair,Reply::Pair{contact:None,..}));
    assert_eq!(serde_json::to_string(&pair).unwrap(),legacy);
    let contact=QqContact{group_link:"https://qm.qq.com/q/test".into(),..Default::default()};
    assert!(contact.validate().is_ok());
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Reply {
    Pair {
        code: String,
        confirmation: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        contact: Option<QqContact>,
    },
    Account {
        uid: String,
        login: String,
    },
    Welcome {
        id: Id,
        token: String,
        room: Room,
        catalog: Vec<Pick>,
        now_ms: u64,
        history: Vec<LogEntry>,
        moderated: bool,
    },
    ChatRejected(String),
    Log(Vec<LogEntry>),
    State(Room),
    Pong {
        sent: u64,
        now_ms: u64,
    },
    Rejected(String),
    Closed(String),
}
