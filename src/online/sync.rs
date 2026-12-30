use super::*;

impl App {
    pub(in crate::app) fn poll_online(&mut self) {
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        self.poll_host();
        while let Some(event) = self.multi.session.link.as_ref().and_then(Link::poll) {
            match event {
                WireEvent::Pair(code, pin, contact) => {
                    let s = &mut self.multi.session;
                    let since = s.pairing.as_ref().map_or_else(Instant::now, |p| p.2);
                    s.pairing = Some((code, pin, since, contact));
                }
                WireEvent::Account { origin, uid, login } => {
                    self.multi.account = Some((origin, uid, login));
                    self.multi.session.pairing = None;
                }
                WireEvent::Clock { base, ms, rtt } => {
                    self.multi.session.clock = Some((base, ms));
                    self.multi.session.rtt = rtt;
                }
                WireEvent::Welcome {
                    room,
                    id,
                    access,
                    catalog,
                    history,
                    moderated,
                } => {
                    let s = &mut self.multi.session;
                    let reconnect = s.connected();
                    s.pairing = None;
                    if !reconnect {
                        if !self.temporary {
                            let _ = fs::write("save/room-server.txt", &access.endpoint.http);
                        }
                        let mut lib = Library::new(&self.db, &self.cfg);
                        lib.challenge = false;
                        lib.auto = false;
                        s.library = Some(std::mem::replace(&mut self.lib, lib));
                        s.screen = Screen::Room;
                        self.multi.code.text = room.code.clone();
                        self.page_time = 0.;
                        self.entered = get_time();
                        cancel_pointer();
                    }
                    s.me = id;
                    s.retry = false;
                    s.access = Some(access);
                    s.catalog = catalog;
                    s.browser.groups.clear();
                    s.browser.art = Art::default();
                    s.chat.moderated = moderated;
                    s.chat.receive(history, id, !reconnect);
                    if reconnect
                        && !matches!(room.phase, Phase::Playing { .. })
                        && s.prepared.take().is_some()
                    {
                        self.audio.stop();
                    }
                    self.apply_room(room, false);
                    if reconnect {
                        let s = &mut self.multi.session;
                        if let Some((round, action)) = &s.pending
                            && *round == s.room.round
                            && matches!(s.room.phase, Phase::Playing { .. })
                        {
                            s.send(action.clone());
                        }
                        self.notice("已重新连接房间");
                    } else {
                        self.sound("Tap4");
                    }
                }
                WireEvent::Log(entries) => {
                    let s = &mut self.multi.session;
                    s.chat.receive(entries, s.me, false);
                }
                WireEvent::ChatRejected(msg) => {
                    self.multi.session.chat.rejected();
                    self.notice(msg);
                }
                WireEvent::State(room) => self.apply_room(room, true),
                WireEvent::Retry => {
                    self.multi.session.retry = true;
                    self.multi.session.chat.rejected();
                }
                WireEvent::Error(e) => {
                    let s = &mut self.multi.session;
                    if s.prepared.is_some()
                        && !s.ready()
                        && !matches!(s.room.phase, Phase::Playing { .. })
                    {
                        s.prepared = None;
                        self.audio.stop();
                        s.send(Action::Status(Status::Idle));
                    }
                    if s.room.upload.is_none() {
                        s.offer = None;
                    }
                    self.notice(e);
                }
                WireEvent::Closed(msg) => {
                    if self.scene == Game && self.stage.online {
                        self.multi.session.link = None;
                        self.multi.session.retry = true;
                        self.notice("房间已断开，本局可以继续游玩");
                    } else {
                        self.close_room();
                        self.notice(msg);
                    }
                    return;
                }
            }
        }
        if !self.multi.active() {
            return;
        }
        self.poll_room_job();
        self.multi.session.art.poll();
        self.multi.session.browser.art.poll();
        self.try_online_start();
    }
    fn apply_room(&mut self, room: Room, live_update: bool) {
        let s = &mut self.multi.session;
        if room.member(s.me).is_none() {
            return;
        }
        let starting = live_update && s.starts_round(&room) && self.scene == Online;
        let changed = room.revision != s.room.revision;
        let reassigned = room.picker != s.room.picker;
        let past = s.room.phase;
        let old_upload = s.room.upload.as_ref().map(|u| u.id);
        s.room = room;
        if starting {
            s.start_cue = Some(Instant::now());
            self.wipe = None;
            cancel_pointer();
        } else if !matches!(s.room.phase, Phase::Playing { .. }) && s.start_cue.take().is_some() {
            self.wipe = None;
        }
        // A brief disconnect never rewinds the local music clock.
        if self.scene == Game && self.stage.online {
            return;
        }
        if matches!(s.room.phase, Phase::Playing { .. }) && s.room.round > s.played {
            s.chat.input.finish_editing();
            s.popup = Default::default();
            s.panel = Panel::None;
            s.replay_after_download = false;
        }
        if changed {
            s.cancel();
            s.ticket = None;
            s.prepared = None;
            s.last_art = None;
            if s.panel != Panel::Chat {
                s.panel = Panel::None;
            }
            if matches!(self.scene, Online | Results) {
                self.audio.stop();
            }
            s.discard_files();
            s.art = Art::default();
            s.media = s
                .offer
                .take()
                .filter(|o| s.room.pick.as_ref() == Some(&o.pick))
                .map(|o| o.media);
        } else if old_upload.is_some() && s.room.upload.is_none() {
            if s.task == Some(Task::Send) {
                s.cancel();
            }
            s.ticket = None;
            s.offer = None;
        }
        if reassigned && s.offer.is_some() && s.room.upload.is_none() {
            s.offer = None;
            if s.panel == Panel::Share {
                s.panel = Panel::None;
            }
        }
        if let Some(u) = s
            .room
            .upload
            .as_ref()
            .filter(|u| u.by == s.me && s.ticket != Some(u.id))
            && let Some(file) = s.offer.as_ref().and_then(|o| o.file.clone())
            && let Some(access) = s.access.clone()
        {
            let ticket = u.id;
            s.ticket = Some(ticket);
            s.busy(Task::Send, move |_| {
                media::upload(&access, ticket, &file)?;
                Ok(Work::Sent)
            });
        }
        if s.room.phase == Phase::Results && past != Phase::Results {
            s.pending = None;
            s.screen = Screen::Scores;
            if s.panel != Panel::Chat {
                s.panel = Panel::None;
            }
            s.prepared = None;
            s.replay_after_download = false;
            self.entered = get_time();
            self.page_time = 0.;
            cancel_pointer();
        } else if s.room.phase == Phase::Lobby && past == Phase::Results {
            if s.task == Some(Task::Prepare) {
                s.cancel();
            }
            s.prepared = None;
            s.replay_after_download = false;
            s.screen = Screen::Room;
            if s.panel != Panel::Chat {
                s.panel = Panel::None;
            }
            if matches!(self.scene, Online | Results) {
                self.audio.stop();
            }
        }
        if changed && s.room.pick.is_some() && s.media.is_none() {
            self.locate_room_chart();
        }
        if starting {
            self.start_sound();
        }
    }
    fn locate_room_chart(&mut self) {
        let s = &mut self.multi.session;
        let (Some(pick), Some(cache)) = (s.room.pick.clone(), s.cache.clone()) else {
            return;
        };
        if let Some(access) = &s.access
            && !matches!(pick.source, Source::Local { .. })
        {
            s.art.request(access, &pick, s.room.revision);
        }
        let candidates = match &pick.source {
            Source::Local {
                song,
                chart,
                branch,
            }
            | Source::Pack {
                song,
                chart,
                branch,
                ..
            } => self
                .db
                .songs
                .iter()
                .enumerate()
                .filter(|(_, v)| &v.id == song)
                .filter_map(|(i, v)| {
                    Some(Local {
                        song: v.clone(),
                        diff: v.charts.iter().position(|c| c.key_name() == chart)?,
                        branch: branch.map(usize::from),
                        index: Some(i),
                    })
                })
                .collect(),
            Source::Custom(_) | Source::Phira(_) => {
                let chapter = if matches!(pick.source, Source::Custom(_)) {
                    self.db.custom()
                } else {
                    self.db.phira()
                };
                self.db.chapters[chapter]
                    .members
                    .iter()
                    .copied()
                    .filter_map(|i| {
                        let v = &self.db.songs[i];
                        match pick.source {
                            Source::Phira(id) if v.id != format!("Phira.{id}") => return None,
                            Source::Custom(_) if pick.title != v.title => return None,
                            _ => {}
                        }
                        Some(Local {
                            song: v.clone(),
                            diff: 0,
                            branch: None,
                            index: Some(i),
                        })
                    })
                    .collect()
            }
            _ => vec![],
        };
        s.busy(Task::Locate, move |_| {
            cache.lookup(&pick, candidates).map(Work::Locate)
        });
    }
    pub(super) fn room_download(&mut self) {
        let s = &mut self.multi.session;
        if s.task.is_some() || s.retry {
            return;
        }
        let (Some(cache), Some(pick), Some(access)) =
            (s.cache.clone(), s.room.pick.clone(), s.access.clone())
        else {
            return;
        };
        if matches!(pick.source, Source::Local { .. }) {
            self.locate_room_chart();
            return;
        }
        let rev = s.room.revision;
        if !s.rest() {
            s.send(Action::Status(Status::Downloading(0)));
        }
        s.busy(Task::Receive, move |progress| {
            cache
                .download(&access, &pick, rev, |update| {
                    let percent = match update {
                        crate::phira::Progress::Receiving(got, Some(n)) if n > 0 => {
                            (got * 95 / n).min(95) as u8
                        }
                        crate::phira::Progress::Checking => 96,
                        crate::phira::Progress::Preparing => 98,
                        _ => 0,
                    };
                    progress.fetch_max(percent, Ordering::Relaxed) != 255
                })
                .map(Work::Receive)
        });
    }
    pub(super) fn send_offer(&mut self) {
        let s = &mut self.multi.session;
        s.panel = Panel::None;
        let Some(offer) = &s.offer else {
            return;
        };
        if !s.picker() {
            if matches!(offer.pick.source, Source::Phira(_)) {
                s.send(Action::Propose(offer.pick.clone()));
                self.notice("已向选曲人提议");
            } else {
                s.offer = None;
                self.notice("只有本轮选曲人能分享本地谱面");
            }
        } else if offer.file.is_some() {
            s.send(Action::Upload(offer.pick.clone()));
        } else {
            s.send(Action::Choose(offer.pick.clone()));
        }
    }
    fn poll_room_job(&mut self) {
        let s = &mut self.multi.session;
        if s.task == Some(Task::Receive) && !s.rest() {
            let pct = s.progress();
            if pct >= s.last_progress + 5 {
                s.last_progress = pct;
                s.send(Action::Status(Status::Downloading(pct)));
            }
        }
        let Some(done) = Job::poll(&mut s.job) else {
            return;
        };
        let task = s.task.take();
        let mut replay = false;
        match done {
            Ok(Work::Locate(Some(mut media)) | Work::Receive(mut media)) => {
                if media.local.index.is_none()
                    && let Some(Pick {
                        source: Source::Pack { song, chart, .. },
                        ..
                    }) = &s.room.pick
                    && let Some(local) = self.db.songs.iter().find(|v| &v.id == song)
                {
                    let d = local.diff(chart);
                    media.local.song.cover = local.art(d).to_owned();
                    media.local.song.blur = local.backdrop(d).to_owned();
                    media.local.song.thumb = local.thumb.clone();
                }
                s.media = Some(media);
                s.problem = None;
                if !s.rest() && s.room.phase == Phase::Lobby {
                    s.send(Action::Status(Status::Idle));
                }
                // "再来一局" while this client still had to obtain the chart.
                replay = s.replay_after_download && matches!(s.room.phase, Phase::Results);
            }
            Ok(Work::Locate(None)) => {
                if !s.rest() && s.room.phase == Phase::Lobby {
                    s.send(Action::Status(Status::Missing));
                }
                let replay_download = s.replay_after_download
                    && matches!(s.room.phase, Phase::Results)
                    && s.room
                        .pick
                        .as_ref()
                        .is_some_and(|p| !matches!(p.source, Source::Local { .. }));
                let automatic =
                    s.automatic && !s.rest() && s.room.pick.as_ref().is_some_and(|p| p.bytes > 0);
                if replay_download || automatic {
                    self.room_download();
                }
            }
            Ok(Work::Offer(offer)) => {
                let custom = offer.file.is_some();
                s.offer = Some(*offer);
                if custom {
                    s.panel = Panel::Share;
                } else {
                    self.send_offer();
                }
            }
            Ok(Work::Sent) => {}
            Ok(Work::Prepare(play)) => {
                if let Err(e) = self.prepare_online_audio(*play) {
                    self.multi.session.send(Action::Status(Status::Idle));
                    self.notice(e);
                }
            }
            Err(e) => {
                if task == Some(Task::Send) {
                    s.send(Action::CancelUpload);
                    s.offer = None;
                } else if matches!(task, Some(Task::Locate | Task::Receive | Task::Prepare)) {
                    if !s.rest() {
                        s.send(Action::Status(if s.media.is_some() {
                            Status::Idle
                        } else {
                            Status::Missing
                        }));
                    }
                    s.problem = Some(e.clone());
                    s.replay_after_download = false;
                }
                self.notice(e);
            }
        }
        if replay {
            self.multi.session.replay_after_download = false;
            self.online_ready();
        }
    }
    pub(super) fn cancel_ready(&mut self) {
        let s = &mut self.multi.session;
        s.cancel();
        s.prepared = None;
        s.replay_after_download = false;
        self.audio.stop();
        if s.ready()
            || s.member()
                .is_some_and(|p| matches!(p.status, Status::Loading | Status::Downloading(_)))
        {
            s.send(Action::Status(if s.media.is_some() {
                Status::Idle
            } else {
                Status::Missing
            }));
        }
    }
}
