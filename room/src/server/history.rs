//! Short-lived room transcript. Only state transitions create notices.
//! The scoreboard updates several times a second and never enters the log.
use super::*;
use std::collections::VecDeque;

pub(super) struct History {
    born: Instant,
    seq: u64,
    entries: VecDeque<LogEntry>,
    recent: HashMap<Id, VecDeque<Instant>>,
    previous: Room,
}

impl Default for History {
    fn default() -> Self {
        Self {
            born: Instant::now(),
            seq: 0,
            entries: VecDeque::new(),
            recent: HashMap::new(),
            previous: Room::default(),
        }
    }
}

impl History {
    pub fn snapshot(&self) -> Vec<LogEntry> {
        self.entries.iter().cloned().collect()
    }
    fn add(&mut self, kind: LogKind, text: String) -> LogEntry {
        self.seq += 1;
        let item = LogEntry {
            seq: self.seq,
            second: self.born.elapsed().as_secs(),
            kind,
            text,
        };
        if self.entries.len() >= HISTORY_LIMIT {
            self.entries.pop_front();
        }
        self.entries.push_back(item.clone());
        item
    }
    pub fn validate(&mut self, r: &Room, id: Id, raw: &str) -> Result<String, &'static str> {
        r.member(id).filter(|m| m.online).ok_or("请先加入房间")?;
        if raw.chars().count() > CHAT_LIMIT {
            return Err("每条消息最多 128 个字符");
        }
        if !raw.chars().all(printable) {
            return Err("消息中有不支持的字符");
        }
        let text = raw.trim();
        if text.is_empty() {
            return Err("请先输入消息");
        }
        let times = self.recent.entry(id).or_default();
        let now = Instant::now();
        while times
            .front()
            .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(6))
        {
            times.pop_front();
        }
        if times.len() >= 4 {
            return Err("发言过快，请稍后再试");
        }
        times.push_back(now);
        Ok(text.to_owned())
    }
    pub fn publish(&mut self, r: &Room, id: Id, text: String) -> Result<LogEntry, &'static str> {
        let m = r.member(id).filter(|m| m.online).ok_or("请先加入房间")?;
        Ok(self.add(
            LogKind::Chat {
                from: id,
                name: m.name.clone(),
            },
            text,
        ))
    }
    pub fn observe(&mut self, r: &Room) -> Vec<LogEntry> {
        let old = std::mem::replace(&mut self.previous, r.clone());
        let mut out = Vec::new();
        let mut post = |kind, text| out.push(self.add(kind, text));
        use LogKind::{Notice, Result as Report, Round};
        for m in &old.members {
            if r.member(m.id).is_none() {
                post(Notice, format!("{} 离开房间", m.name));
            }
        }
        for m in &r.members {
            let Some(prev) = old.member(m.id) else {
                let action = if old.members.is_empty() {
                    "创建了房间"
                } else {
                    "加入房间"
                };
                post(Notice, format!("{} {action}", m.name));
                continue;
            };
            if m.online != prev.online {
                post(
                    Notice,
                    format!(
                        "{} {}",
                        m.name,
                        if m.online {
                            "已重新连接"
                        } else {
                            "暂时断开连接"
                        }
                    ),
                );
            }
            if m.online
                && m.status != prev.status
                && r.phase == old.phase
                && r.revision == old.revision
                && r.round == old.round
            {
                let label = match m.status {
                    Status::Ready if r.phase == Phase::Results => Some("同意再来一局"),
                    Status::Ready => Some("已准备"),
                    Status::Rest => Some("本局休息"),
                    Status::Idle if prev.status == Status::Ready => Some("取消准备"),
                    Status::Idle if prev.status == Status::Rest => Some("已重新加入"),
                    _ => None,
                };
                if let Some(label) = label {
                    post(Notice, format!("{} {label}", m.name));
                }
            }
            if m.playing && !prev.dnf && m.dnf {
                post(Notice, format!("{} 未完成本局", m.name));
            }
            if m.finished && !prev.finished {
                let v = m.score;
                post(
                    Report,
                    format!(
                        "{}    {:07}    {:.2}%    最高连击 {}\nPerfect {}     Good {}     Bad {}     Miss {}",
                        m.name,
                        v.points(r.notes),
                        v.accuracy() * 100.,
                        v.max_combo,
                        v.perfect,
                        v.good,
                        v.bad,
                        v.miss
                    ),
                );
            }
        }
        if old.host != 0 && old.host != r.host && r.host != 0 {
            post(Notice, format!("{} 接任房主", r.name(r.host)));
        }
        if r.mode != old.mode && old.host != 0 {
            post(
                Notice,
                if r.mode == Mode::Rotate {
                    "已切换为轮流选曲".into()
                } else {
                    "已切换为房主选曲".into()
                },
            );
        }
        if r.proposal != old.proposal
            && let Some((id, p)) = &r.proposal
        {
            post(
                Notice,
                format!("{} 提议了《{}》  {}", r.name(*id), p.title, p.difficulty),
            );
        }
        if r.upload.is_some()
            && old.upload.is_none()
            && let Some(u) = &r.upload
        {
            post(Notice, format!("{} 正在分享自定义谱面", r.name(u.by)));
        }
        if r.revision != old.revision
            && let Some(pick) = &r.pick
        {
            let branch = match &pick.source {
                Source::Local { branch, .. } | Source::Pack { branch, .. } => branch
                    .and_then(|n| b"RANDOM".get(n as usize))
                    .map(|b| format!("  /  {}", *b as char)),
                _ => None,
            }
            .unwrap_or_default();
            post(
                Notice,
                format!(
                    "{} 选择了《{}》  {}  Lv.{}{}",
                    r.name(r.picker),
                    pick.title,
                    pick.difficulty,
                    pick.level as u32,
                    branch
                ),
            );
        }
        if old.round != r.round && matches!(r.phase, Phase::Playing { .. }) {
            post(Round, format!("第 {} 局开始", r.round));
        }
        if old.phase != r.phase && r.phase == Phase::Results {
            let mut standings = vec![format!("第 {} 局排名", r.round)];
            for m in r.ranked() {
                if let Some(place) = r.rank(m.id) {
                    standings.push(format!(
                        "{place}    {}    {:07}    {:.2}%",
                        m.name,
                        m.score.points(r.notes),
                        m.score.accuracy() * 100.
                    ));
                }
            }
            if standings.len() == 1 {
                standings.push("本局无人完成".into());
            }
            post(Round, standings.join("\n"));
        }
        if r.picker != 0 && r.picker != old.picker && r.mode == Mode::Rotate {
            post(Notice, format!("轮到 {} 选曲", r.name(r.picker)));
        }
        self.recent.retain(|id, _| r.member(*id).is_some());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transcript_is_bounded_and_does_not_repeat_progress() {
        let mut log = History::default();
        let mut r = Room {
            host: 7,
            picker: 7,
            members: vec![Member {
                id: 7,
                name: "test".into(),
                online: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(log.observe(&r).len(), 1);
        r.members[0].status = Status::Ready;
        assert_eq!(log.observe(&r).len(), 1);
        r.members[0].elapsed_ms = 150;
        assert!(log.observe(&r).is_empty());
        for _ in 0..HISTORY_LIMIT + 3 {
            log.add(LogKind::Notice, "msg".into());
        }
        let list = log.snapshot();
        assert_eq!(list.len(), HISTORY_LIMIT);
        assert!(list.windows(2).all(|v| v[0].seq + 1 == v[1].seq));
    }
    #[test]
    fn chat_binds_author_rejects_injection_and_limits_bursts() {
        let mut log = History::default();
        let r = Room {
            members: vec![Member {
                id: 9,
                name: "test".into(),
                online: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        for s in [
            "",
            "\r\n系统",
            "a\u{202e}b",
            "\u{200b}",
            "   ",
            &"字".repeat(129),
        ] {
            assert!(log.validate(&r, 9, s).is_err());
        }
        assert!(log.validate(&r, 10, "hi").is_err());
        for _ in 0..4 {
            let checked = log.validate(&r, 9, "  你好  ").unwrap();
            let m = log.publish(&r, 9, checked).unwrap();
            assert_eq!(m.text, "你好");
            assert_eq!(
                m.kind,
                LogKind::Chat {
                    from: 9,
                    name: "test".into()
                }
            );
        }
        assert!(log.validate(&r, 9, "hi").is_err());
    }
}
