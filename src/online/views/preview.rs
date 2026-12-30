//! Deterministic preview fixtures for --online-preview, kept out of the live UI.
use super::*;
impl App {
    async fn online_snap(&mut self, name: &str, time: f32) {
        let s = &mut self.multi.session;
        s.popup.show(s.panel);
        self.page_time = time;
        clear_background(BLACK);
        begin_pointer(motion::idle_position(), false, false, false);
        self.draw();
        next_frame().await;
        clear_background(BLACK);
        begin_pointer(motion::idle_position(), false, false, false);
        self.draw();
        screenshot(name);
        next_frame().await;
    }

    /// `--online-preview` renders the room screens from deterministic local
    /// state. It needs no server and writes only preview/*.png.
    pub(in crate::app) async fn online_preview(&mut self) {
        self.temporary = true;
        self.lib.chapter = 0;
        self.lib.deck.reset(0, self.db.chapters.len());
        self.go(Chapters);
        self.online_snap("online-chapters", 1.2).await;
        self.open_multiplayer();
        self.multi.address.text = "127.0.0.1:19790".into();
        self.online_snap("online-home", 1.2).await;
        self.multi.address.text = BETA_SERVER.into();
        self.online_snap("online-beta-server", 1.2).await;
        self.multi.address.text = "http://play.example.net:19790".into();
        {
            self.multi.session.panel = Panel::InsecureHttp;
            self.multi.session.popup = Popup::default();
        }
        self.online_snap("online-http-warning", 1.2).await;
        self.multi.address.text = "127.0.0.1:19790".into();
        self.multi.session.panel = Panel::None;
        clear_background(BLACK);
        begin_pointer(motion::idle_position(), false, false, false);
        self.page_time = 0.39;
        self.online_home(true);
        screenshot("online-connecting");
        next_frame().await;
        self.multi.session.pairing = Some((
            "ABCDEFGH".into(),
            None,
            Instant::now(),
            Some(QqContact {
                group_number: "123456789".into(),
                group_link: "https://qm.qq.com/q/example".into(),
                bot_name: "OpPhilon 验证助手".into(),
            }),
        ));
        clear_background(BLACK);
        begin_pointer(motion::idle_position(), false, false, false);
        self.online_home(true);
        screenshot("online-qq-pair");
        next_frame().await;
        self.multi.session.pairing = None;
        let Some(id) = self
            .db
            .chapters
            .first()
            .and_then(|c| c.members.first().copied())
            .or_else(|| (!self.db.songs.is_empty()).then_some(0))
        else {
            return;
        };
        let song = self.db.songs[id].clone();
        let Some(diff) = song
            .charts
            .iter()
            .position(|c| c.difficulty == "IN")
            .or_else(|| (!song.charts.is_empty()).then_some(0))
        else {
            return;
        };
        let chart = song.charts[diff].clone();
        let pick = Pick {
            source: Source::Server("a".repeat(64)),
            title: song.title.clone(),
            composer: song.composer.clone(),
            difficulty: chart.difficulty.clone(),
            level: chart.level,
            bytes: 13_212_057,
            fingerprint: "b".repeat(64),
        };
        let local = Local {
            song: song.clone(),
            diff,
            branch: None,
            index: Some(id),
        };
        let media = Media {
            local,
            temporary: false,
            fingerprint: pick.fingerprint.clone(),
        };
        let mut custom = pick.clone();
        custom.source = Source::Custom("c".repeat(64));
        let member = |id: Id, name: &str, avatar: u32, status: Status| Member {
            id,
            name: name.into(),
            avatar,
            online: true,
            status,
            ..Default::default()
        };
        let members = || {
            vec![
                member(1, "Kite", 0, Status::Ready),
                member(2, "Mori", 1, Status::Ready),
                member(3, "Pigeon", 2, Status::Missing),
            ]
        };
        let room = |pick: Pick, members: Vec<Member>, phase: Phase, round: u64, notes: u32| Room {
            code: "K7M4QH".into(),
            host: 1,
            mode: Mode::Host,
            picker: 1,
            members,
            revision: 1,
            round,
            phase,
            pick: Some(pick),
            notes,
            upload: None,
            proposal: None,
        };
        {
            let s = &mut self.multi.session;
            *s = Session::default();
            s.me = 1;
            s.screen = Screen::Room;
            s.room = room(pick.clone(), members(), Phase::Lobby, 0, 1000);
            s.media = Some(media.clone());
        }
        self.online_snap("online-room", 1.2).await;
        {
            let s = &mut self.multi.session;
            *s = Session::default();
            s.me = 1;
            s.screen = Screen::Server;
            s.room = room(pick.clone(), members(), Phase::Lobby, 0, 1000);
            s.catalog = self
                .db
                .songs
                .iter()
                .filter(|v| v.id == song.id)
                .chain(self.db.songs.iter().filter(|v| v.id != song.id).take(6))
                .flat_map(|v| {
                    v.charts.iter().map(move |c| Pick {
                        source: Source::Pack {
                            song: v.id.clone(),
                            chart: c.key_name().into(),
                            branch: None,
                            hash: String::new(),
                        },
                        title: v.title.clone(),
                        composer: v.composer.clone(),
                        difficulty: c.difficulty.clone(),
                        level: c.level,
                        bytes: 13_212_057,
                        fingerprint: String::new(),
                    })
                })
                .collect();
        }
        self.online_snap("online-server", 1.2).await;
        {
            let s = &mut self.multi.session;
            *s = Session::default();
            s.me = 3;
            s.screen = Screen::Room;
            s.room = room(custom.clone(), members(), Phase::Lobby, 0, 1000);
            s.art.tex = Some(texture(song.art(diff)));
        }
        self.online_snap("online-room-relay", 1.2).await;
        self.multi.session.task = Some(Task::Receive);
        self.multi.session.last_progress = 48;
        self.multi.session.room.members[2].status = Status::Downloading(48);
        self.online_snap("online-room-loading", 1.2).await;
        {
            let s = &mut self.multi.session;
            *s = Session::default();
            s.me = 1;
            s.screen = Screen::Room;
            s.room = room(
                pick.clone(),
                vec![
                    member(1, "Kite", 0, Status::Ready),
                    member(2, "Mori", 1, Status::Ready),
                    member(3, "Pigeon", 2, Status::Ready),
                ],
                Phase::Lobby,
                0,
                1000,
            );
            s.media = Some(media.clone());
        }
        self.online_snap("online-room-ready", 1.2).await;
        {
            self.multi.session.panel = Panel::Control;
            self.multi.session.rtt = 24;
        }
        self.online_snap("online-room-settings", 1.2).await;
        {
            let s = &mut self.multi.session;
            s.panel = Panel::Leave;
            s.room.upload = Some(opphilon_room::Upload {
                id: 1,
                by: 1,
                percent: 68,
            });
        }
        self.online_snap("online-room-leave", 1.2).await;
        {
            let s = &mut self.multi.session;
            *s = Session::default();
            s.me = 3;
            s.screen = Screen::Scores;
            s.media = Some(media.clone());
            s.played = 1;
            s.room = room(
                pick.clone(),
                vec![
                    Member {
                        id: 1,
                        name: "Kite".into(),
                        avatar: 0,
                        online: true,
                        status: Status::Idle,
                        playing: true,
                        finished: true,
                        score: Score {
                            perfect: 979,
                            good: 20,
                            bad: 0,
                            miss: 1,
                            max_combo: 940,
                        },
                        ..Default::default()
                    },
                    Member {
                        id: 2,
                        name: "Mori".into(),
                        avatar: 1,
                        online: true,
                        status: Status::Idle,
                        playing: true,
                        finished: true,
                        score: Score {
                            perfect: 994,
                            good: 6,
                            bad: 0,
                            miss: 0,
                            max_combo: 1000,
                        },
                        ..Default::default()
                    },
                    Member {
                        id: 3,
                        name: "Pigeon".into(),
                        avatar: 2,
                        online: true,
                        status: Status::Idle,
                        playing: true,
                        finished: true,
                        score: Score {
                            perfect: 990,
                            good: 10,
                            bad: 0,
                            miss: 0,
                            max_combo: 1000,
                        },
                        ..Default::default()
                    },
                ],
                Phase::Results,
                1,
                1000,
            );
        }
        self.stage = Stage {
            online: true,
            room_song: Some(song.clone()),
            current: (id, diff),
            results: vec![Stats {
                score: 996_850,
                accuracy: 0.9965,
                combo: 1000,
                max_combo: 1000,
                perfect: 990,
                good: 10,
                bad: 0,
                miss: 0,
                total: 1000,
                early: 3,
                late: 7,
            }],
            ..Default::default()
        };
        self.online_snap("online-results", 1.2).await;
        use opphilon_room::{LogEntry, LogKind};
        let s = &mut self.multi.session;
        let demo = [
            (0, LogKind::Notice, "Kite 创建了房间"),
            (3, LogKind::Notice, "Pigeon 加入房间"),
            (4, LogKind::Notice, "Mori 加入房间"),
            (
                9,
                LogKind::Chat {
                    from: 3,
                    name: "Pigeon".into(),
                },
                "先来一局热身？",
            ),
            (
                15,
                LogKind::Chat {
                    from: 2,
                    name: "Mori".into(),
                },
                "好，选 IN 吧，打完轮流选曲。",
            ),
            (21, LogKind::Notice, "Kite 选择了《Glaciaxion》  IN  Lv.12"),
            (25, LogKind::Notice, "Pigeon 已准备"),
            (27, LogKind::Notice, "Mori 已准备"),
            (29, LogKind::Round, "第 1 局开始"),
            (
                161,
                LogKind::Result,
                "Mori    0998110    99.79%    最高连击 1000\nPerfect 994     Good 6     Bad 0     Miss 0",
            ),
            (
                161,
                LogKind::Result,
                "Pigeon    0996850    99.65%    最高连击 1000\nPerfect 990     Good 10     Bad 0     Miss 0",
            ),
            (
                161,
                LogKind::Result,
                "Kite    0986800    99.20%    最高连击 940\nPerfect 979     Good 20     Bad 0     Miss 1",
            ),
            (
                162,
                LogKind::Round,
                "第 1 局排名\n1    Mori    0998110    99.79%\n2    Pigeon    0996850    99.65%\n3    Kite    0986800    99.20%",
            ),
            (
                163,
                LogKind::Chat {
                    from: 2,
                    name: "Mori".into(),
                },
                "就差一点点！再来一局？",
            ),
            (
                165,
                LogKind::Chat {
                    from: 3,
                    name: "Pigeon".into(),
                },
                "好，等我一下。",
            ),
        ];
        s.chat.receive(
            demo.into_iter()
                .enumerate()
                .map(|(i, (second, kind, text))| LogEntry {
                    seq: i as u64 + 1,
                    second,
                    kind,
                    text: text.into(),
                })
                .collect(),
            s.me,
            true,
        );
        s.chat.moderated = true;
        s.panel = Panel::Chat;
        self.online_snap("online-messages", 1.2).await;
    }
}
