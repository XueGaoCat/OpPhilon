use super::*;

fn score(stats: Stats) -> Score {
    Score {
        perfect: stats.perfect,
        good: stats.good,
        bad: stats.bad,
        miss: stats.miss,
        max_combo: stats.max_combo,
    }
}
impl App {
    pub(super) fn online_ready(&mut self) {
        let s = &mut self.multi.session;
        if s.retry || s.task.is_some() || s.prepared.is_some() || s.room.upload.is_some() {
            return;
        }
        let Some(m) = s.media.clone() else {
            return;
        };
        let mirror = s.mirror;
        // Pressing the action again after a break re-joins the next round.
        if s.rest() {
            s.send(Action::Status(Status::Idle));
        }
        s.replay_after_download = false;
        s.send(Action::Status(Status::Loading));
        s.busy(Task::Prepare, move |_| {
            m.local
                .load(&m.fingerprint, mirror)
                .map(|p| Work::Prepare(Box::new(p)))
        });
    }
    pub(super) fn prepare_online_audio(&mut self, play: Play) -> Result<(), String> {
        let s = &mut self.multi.session;
        let m = s.media.as_ref().ok_or("选曲已更改")?;
        let local = &m.local;
        let (_, path) = local.files()?;
        let notes = play.stats().total;
        let length = self
            .audio
            .prepare_game(path, play.has_noise())?
            .max(play.end_time());
        if !length.is_finite() || length <= 0. || length > 14405. {
            self.audio.stop();
            return Err("谱面时长异常".into());
        }
        let fx = crate::play::effects::ChartFxRenderer::new(play.chart_effects());
        Play::preload();
        if self.cfg.fx {
            self.cfg.hit_style.preload();
        }
        texture(local.song.art(local.diff));
        texture(local.song.backdrop(local.diff));
        s.prepared = Some(Stage {
            online: true,
            room_song: local.index.is_none().then(|| local.song.clone()),
            current: (local.index.unwrap_or(0), local.diff),
            branch: local.branch,
            play: Some(play),
            chart_fx: Some(fx),
            track: path.to_owned(),
            last_tap: -1.,
            best: self.cfg.best(&local.song, local.diff),
            length: length.max(length + self.cfg.offset * 0.001),
            ..Default::default()
        });
        s.send(Action::Ready {
            fingerprint: m.fingerprint.clone(),
            notes,
            length_ms: (length * 1000.).ceil() as u32,
        });
        Ok(())
    }
    pub(super) fn try_online_start(&mut self) {
        let s = &mut self.multi.session;
        let Phase::Playing { start_ms } = s.room.phase else {
            return;
        };
        if s.room.round <= s.played || self.scene == Game {
            return;
        }
        let now = s.server_ms();
        if now < start_ms {
            return;
        }
        if s.start_cue.take().is_some() {
            self.wipe = None;
        }
        if !s
            .member()
            .is_some_and(|p| p.playing && !p.finished && !p.dnf)
        {
            s.played = s.room.round;
            s.screen = Screen::Room;
            return;
        }
        s.played = s.room.round;
        let Some(stage) = s
            .prepared
            .take()
            .filter(|_| now - start_ms < 1000 && self.scene == Online)
        else {
            s.send(Action::Forfeit);
            self.audio.stop();
            self.notice("未能及时开始，已保留房间席位");
            return;
        };
        s.pending = None;
        s.last_update = 0.;
        s.exit_until = 0.;
        self.stage = stage;
        self.go(Game);
        self.audio.pause(false);
    }
    pub(in crate::app) fn online_hud(&mut self, stats: Stats, b: Rect) {
        let s = &mut self.multi.session;
        if get_time() - s.last_update >= 0.25 && !s.retry {
            s.last_update = get_time();
            s.send(Action::Progress {
                elapsed_ms: (self.stage.time * 1000.) as u32,
                score: score(stats),
            });
        }
        if self.multi.hud_mode >= 2 {
            return;
        }
        let text = if s.retry {
            "重新连接中".into()
        } else {
            let list = s.room.ranked();
            let pos = list.iter().position(|v| v.id == s.me).unwrap_or(0);
            if self.multi.hud_mode == 1 {
                format!("{} / {}", pos + 1, list.len())
            } else {
                let rival = list.get(if pos == 0 { 1 } else { pos - 1 });
                let delta = rival
                    .filter(|m| {
                        !m.dnf
                            && m.online
                            && m.elapsed_ms.abs_diff((self.stage.time * 1000.) as u32) < 800
                    })
                    .map(|p| {
                        format!(
                            "{:+}",
                            i64::from(score(stats).points(stats.total))
                                - i64::from(p.score.points(stats.total))
                        )
                    })
                    .unwrap_or_else(|| "同步中".into());
                format!("{} / {}     {delta}", pos + 1, list.len())
            }
        };
        // Respect custom score placement/visibility. Never claim touch input.
        if let Some(play) = self.stage.play.as_ref() {
            let y = if self.cfg.show_acc { 141. } else { 112. };
            play.hud(
                self.stage.time - self.cfg.offset / 1000.,
                "score",
                vec2(b.right() - 58., b.y + y),
                |c| {
                    right(&text, b.right() - 58., b.y + y, 20., a(c, 0.8));
                },
            );
        }
    }
    pub(in crate::app) fn online_exit(&mut self) {
        if get_time() < self.multi.session.exit_until {
            self.finish_online(None);
        } else {
            self.multi.session.exit_until = get_time() + 3.;
            self.notice("再按一次退出本局，其他玩家将继续游玩");
        }
    }
    pub(in crate::app) fn finish_online(&mut self, result: Option<Stats>) {
        if let Some(stats) = result {
            self.stage.results.push(stats);
            if self.stage.room_song.is_none() && !self.temporary && self.rehearsal.is_none() {
                let (id, diff) = self.stage.current;
                self.cfg.record(&self.db.songs[id], diff, stats);
                self.rks = self.cfg.rks(&self.db.songs);
                if let Err(e) = self.try_save() {
                    self.notice(format!("无法保存个人成绩  {e}"));
                }
            }
        }
        self.audio.stop();
        self.stage.play = None;
        self.stage.chart_fx = None;
        self.multi.session.played_files();
        if self.multi.session.link.is_none() {
            // Keep the local play report when the room vanished mid-song. The
            // personal score was already saved above; only the room ranking is
            // unavailable.
            let report = result.is_some();
            let mut old = std::mem::take(&mut self.multi.session);
            if let Some(mut library) = old.library.take() {
                library.refresh_stats(&self.db, &self.cfg);
                self.lib = library;
            }
            // The server copy has been retired. Never offer an offline retry
            // of the stale filename, or accidentally use the fallback song.
            self.stage.online = true;
            if report {
                self.go(Results);
            } else {
                self.stage = Stage::default();
                self.go(Online);
            }
            self.notice("房间已断开，本局没有房间排名");
            return;
        }
        let s = &mut self.multi.session;
        if s.played == s.room.round && matches!(s.room.phase, Phase::Playing { .. }) {
            let action = result.map_or(Action::Forfeit, |v| Action::Finish(score(v)));
            s.pending = Some((s.played, action.clone()));
            if !s.retry {
                s.send(action);
            }
        }
        s.screen = if s.room.phase == Phase::Lobby {
            Screen::Room
        } else {
            Screen::Scores
        };
        s.panel = Panel::None;
        self.go(Online);
    }
}
