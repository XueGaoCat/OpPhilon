//! Deterministic room transitions. Player order is the join sequence, never a UI sort order.
use crate::*;

pub(super) struct Game {
    pub room: Room,
    next_id: Id,
    fingerprint: String,
    length_ms: u32,
    deadline: u64,
    rotate_after: Option<Id>,
    next_upload: u64,
    pub draft: Option<Pick>,
}
type Check<T = ()> = Result<T, &'static str>;

impl Game {
    pub fn new(code: String, mode: Mode) -> Self {
        Self {
            room: Room {
                code,
                mode,
                ..Room::default()
            },
            next_id: 1,
            fingerprint: String::new(),
            length_ms: 0,
            deadline: 0,
            rotate_after: None,
            next_upload: 1,
            draft: None,
        }
    }
    pub fn join(&mut self, name: String, avatar: u32) -> Check<Id> {
        if self.room.members.len() >= MAX_PLAYERS {
            return Err("房间已满");
        }
        if matches!(self.room.phase, Phase::Playing { .. }) {
            return Err("本局进行中，请在结算后加入");
        }
        let name = name
            .trim()
            .chars()
            .filter(|&c| printable(c))
            .take(24)
            .collect::<String>();
        if name.is_empty() {
            return Err("请填写昵称");
        }
        let id = self.next_id;
        self.next_id += 1;
        self.room.members.push(Member {
            id,
            name,
            avatar,
            online: true,
            ..Default::default()
        });
        if self.room.host == 0 {
            self.room.host = id;
            self.room.picker = id;
        }
        if self.room.phase == Phase::Results {
            self.lobby();
        }
        Ok(id)
    }
    fn next(&self, after: Id) -> Option<Id> {
        self.room
            .members
            .iter()
            .filter(|m| m.available())
            .min_by_key(|m| (m.id <= after, m.id))
            .map(|m| m.id)
    }
    pub fn connected(&mut self, id: Id, yes: bool) {
        if let Some(p) = self.room.members.iter_mut().find(|m| m.id == id) {
            p.online = yes;
            if !yes && p.status != Status::Rest {
                p.status = Status::Idle;
            }
        }
        if yes && self.room.host == 0 {
            self.room.host = id;
            self.room.picker = id;
            if let Some(p) = self.room.members.iter_mut().find(|m| m.id == id) {
                p.status = Status::Idle;
            }
        }
    }
    pub fn leave(&mut self, id: Id, now: u64) {
        let r = &mut self.room;
        r.members.retain(|m| m.id != id);
        if r.proposal.as_ref().is_some_and(|(who, _)| *who == id) {
            r.proposal = None;
        }
        if r.upload.as_ref().is_some_and(|u| u.by == id) {
            self.cancel_upload();
        }
        if self.room.host == id {
            self.room.host = self
                .next(0)
                .or_else(|| self.room.members.iter().find(|m| m.online).map(|m| m.id))
                .unwrap_or(0);
            if let Some(h) = self
                .room
                .members
                .iter_mut()
                .find(|m| m.id == self.room.host)
                && h.status == Status::Rest
            {
                h.status = Status::Idle;
            }
        }
        if self.room.picker == id || self.room.mode == Mode::Host {
            self.room.picker = if self.room.mode == Mode::Host {
                self.room.host
            } else {
                self.next(id).unwrap_or(self.room.host)
            };
        }
        if self.room.phase == Phase::Results {
            self.lobby();
        }
        self.tick(now);
    }
    fn cancel_upload(&mut self) {
        self.draft = None;
        self.room.upload = None;
    }
    pub fn fail_upload(&mut self, by: Id, ticket: u64) {
        if self
            .room
            .upload
            .as_ref()
            .is_some_and(|u| u.by == by && u.id == ticket)
        {
            self.cancel_upload();
        }
    }
    fn publish(&mut self, pick: Pick) {
        self.cancel_upload();
        self.room.revision += 1;
        self.room.notes = 0;
        self.room.proposal = None;
        self.fingerprint.clone_from(&pick.fingerprint);
        self.length_ms = 0;
        self.room.pick = Some(pick);
        for p in &mut self.room.members {
            if p.status != Status::Rest {
                p.status = Status::Idle;
            }
        }
    }
    pub fn commit(&mut self, id: Id, ticket: u64) -> Check {
        if self.room.picker != id
            || self.room.phase != Phase::Lobby
            || !self
                .room
                .upload
                .as_ref()
                .is_some_and(|u| u.id == ticket && u.by == id)
        {
            return Err("上传已取消或选曲权发生变化");
        }
        let pick = self.draft.take().ok_or("没有待发布谱面")?;
        self.publish(pick);
        Ok(())
    }
    fn lobby(&mut self) {
        if self.room.phase == Phase::Results && self.room.mode == Mode::Rotate {
            self.room.pick = None;
            self.room.revision += 1;
            self.room.notes = 0;
            self.fingerprint.clear();
            self.length_ms = 0;
        }
        self.room.phase = Phase::Lobby;
        self.deadline = 0;
        for p in &mut self.room.members {
            if p.status != Status::Rest {
                p.status = Status::Idle;
            }
        }
    }
    fn start(&mut self, now: u64) -> Check {
        if !self.room.ready() {
            return Err("至少需要两位玩家，且所有参赛者都已准备");
        }
        // Allow only enough lead time for a network hop. No countdown scene.
        let start_ms = now + 350;
        if self.room.phase == Phase::Lobby {
            self.rotate_after = (self.room.mode == Mode::Rotate).then_some(self.room.picker);
        } else {
            // A unanimous replay keeps the next player's turn.
            self.rotate_after = None;
        }
        self.room.phase = Phase::Playing { start_ms };
        self.room.proposal = None;
        self.deadline = start_ms + u64::from(self.length_ms) + 20_000;
        self.room.round += 1;
        for p in &mut self.room.members {
            p.playing = p.status == Status::Ready;
            p.finished = false;
            p.dnf = false;
            p.score = Score::default();
            p.elapsed_ms = 0;
        }
        Ok(())
    }
    pub fn tick(&mut self, now: u64) -> bool {
        if self.room.phase == Phase::Results && now >= self.deadline {
            self.lobby();
            return true;
        }
        if !matches!(self.room.phase, Phase::Playing { .. }) {
            return false;
        }
        if now < self.deadline
            && self
                .room
                .members
                .iter()
                .any(|p| p.playing && !p.dnf && !p.finished)
        {
            return false;
        }
        for p in &mut self.room.members {
            if p.playing && !p.finished {
                p.dnf = true;
            }
            if p.status != Status::Rest {
                p.status = Status::Idle;
            }
        }
        if let Some(last) = self.rotate_after.take() {
            self.room.picker = self.next(last).unwrap_or(self.room.host);
        }
        self.room.phase = Phase::Results;
        self.deadline = now + 15_000;
        true
    }
    pub fn act(&mut self, id: Id, revision: u64, round: u64, action: Action, now: u64) -> Check {
        if self.room.revision != revision || self.room.round != round {
            return Err("选曲或对局已经改变");
        }
        let index = self
            .room
            .members
            .iter()
            .position(|p| p.id == id && p.online)
            .ok_or("请重新加入房间")?;
        let host = id == self.room.host;
        let picker = id == self.room.picker;
        if let Phase::Playing { start_ms } = self.room.phase {
            let p = &mut self.room.members[index];
            if !p.playing || p.dnf {
                return Err("本局没有参赛");
            }
            if p.finished {
                return if matches!(action,Action::Finish(v) if v==p.score) {
                    Ok(())
                } else {
                    Err("本局已经提交")
                };
            }
            match action {
                Action::Progress { score, elapsed_ms } => {
                    if !score.valid(self.room.notes, false)
                        || elapsed_ms < p.elapsed_ms
                        || score.judged() < p.score.judged()
                        || elapsed_ms > self.length_ms.saturating_add(2000)
                    {
                        return Err("游玩进度无效");
                    }
                    p.score = score;
                    p.elapsed_ms = elapsed_ms;
                }
                Action::Finish(score) => {
                    if now < start_ms || !score.valid(self.room.notes, true) {
                        return Err("判定数量与谱面不一致");
                    }
                    p.finished = true;
                    p.score = score;
                }
                Action::Forfeit => {
                    p.dnf = true;
                }
                _ => return Err("本局已经开始"),
            }
            self.tick(now);
            return Ok(());
        }
        let result = self.room.phase == Phase::Results;
        if result
            && !matches!(
                action,
                Action::Back | Action::Ready { .. } | Action::Status(_)
            )
        {
            return Err("请先回到房间");
        }
        match action {
            Action::Back if result => self.lobby(),
            Action::Mode(mode) if host => {
                self.cancel_upload();
                self.room.mode = mode;
                self.room.picker = id;
            }
            Action::Pass if (host || picker) && self.room.mode == Mode::Rotate => {
                let next = self.next(self.room.picker).ok_or("没有其他选曲人")?;
                if next == self.room.picker {
                    return Err("没有其他选曲人");
                }
                self.cancel_upload();
                self.room.picker = next;
            }
            Action::Transfer(to) if host => {
                if !self.room.member(to).is_some_and(Member::available) {
                    return Err("对方暂时无法接任");
                }
                self.room.host = to;
                if self.room.mode == Mode::Host {
                    self.cancel_upload();
                    self.room.picker = to;
                }
            }
            Action::Choose(pick)
                if picker && !matches!(pick.source, Source::Custom(_)) && pick.valid() =>
            {
                self.publish(pick);
            }
            Action::Propose(pick)
                if !picker
                    && pick.valid()
                    && matches!(
                        pick.source,
                        Source::Server(_) | Source::Pack { .. } | Source::Phira(_)
                    ) =>
            {
                self.room.proposal = Some((id, pick));
            }
            Action::Decline if picker => self.room.proposal = None,
            Action::Upload(pick)
                if picker && matches!(pick.source, Source::Custom(_)) && pick.valid() =>
            {
                if self.draft.is_some() {
                    return Err("正在上传，请先取消");
                }
                self.room.upload = Some(Upload {
                    id: self.next_upload,
                    by: id,
                    percent: 0,
                });
                self.next_upload += 1;
                self.draft = Some(pick);
            }
            Action::CancelUpload if picker || host => self.cancel_upload(),
            Action::Status(status) => {
                if matches!(status, Status::Ready | Status::Downloading(101..)) {
                    return Err("无效的准备状态");
                }
                if status == Status::Rest {
                    if host || result {
                        return Err("房主需先转交房间");
                    }
                    if picker {
                        self.cancel_upload();
                        self.room.picker = self.next(id).unwrap_or(self.room.host);
                    }
                }
                self.room.members[index].status = status;
            }
            Action::Ready {
                fingerprint,
                notes,
                length_ms,
            } => {
                if self.room.pick.is_none()
                    || !digest_ok(&fingerprint)
                    || !(1..=500_000).contains(&notes)
                    || !(1..=14_405_000).contains(&length_ms)
                {
                    return Err("请先核对本局谱面");
                }
                if !self.fingerprint.is_empty() && self.fingerprint != fingerprint
                    || self.room.notes != 0 && self.room.notes != notes
                {
                    return Err("谱面版本不同，请重新获取");
                }
                if self.room.members[index].status == Status::Rest {
                    return Err("请先加入本局");
                }
                self.fingerprint = fingerprint;
                self.room.notes = notes;
                self.length_ms = self.length_ms.max(length_ms);
                self.room.members[index].status = Status::Ready;
                if result && self.room.ready() {
                    self.start(now)?;
                }
            }
            Action::Start if host => self.start(now)?,
            _ => return Err("操作无效或没有对应权限"),
        }
        Ok(())
    }
}
