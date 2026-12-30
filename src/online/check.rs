//! Desktop smoke route: real input, GL pixels, local room, HTTP, gameplay and cleanup.
//! Run with --multiplayer-check --mute. Never enters an external room.
use super::*;
use opphilon_room::server::Server;
use std::time::Duration;

fn pixel(image: &Image, x: f32) -> [u8; 4] {
    let i = (usize::from(image.height) / 2 * usize::from(image.width)
        + (image.width as f32 * x) as usize)
        * 4;
    image.bytes[i..i + 4].try_into().unwrap()
}
fn expect_color(actual: [u8; 4], expected: [u8; 4]) {
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(&x, y)| x.abs_diff(y) <= 2),
        "{actual:?} vs {expected:?}"
    );
}

async fn check_alpha() {
    use crate::skin::blend;
    let (sw, sh) = miniquad::window::screen_size();
    assert_eq!((screen_width(), screen_height()), (sw, sh));
    let p = vec2(524., 343.);
    assert!(
        camera()
            .screen_to_world(camera().world_to_screen(p))
            .distance(p)
            < 0.01
    );
    let adapted = [32, 96, 160, 128];
    let mut bytes = adapted;
    blend::prepare_rgba(&mut bytes);
    let tex = Texture2D::from_rgba8(1, 1, &bytes);
    let rt = render_target(320, 180);
    let backdrop = Color::from_rgba(224, 192, 128, 255);
    let swatches = || {
        clear_background(backdrop);
        // The first line is an unmodified macroquad reference.
        let line = |x| draw_line(x, 0., x, 180., 64., Color::from_rgba(32, 96, 160, 128));
        line(40.);
        blend::straight(|| line(120.));
        blend::draw(|| {
            for (i, tint) in [WHITE, Color::from_rgba(255, 255, 255, 128)]
                .into_iter()
                .enumerate()
            {
                draw_texture_ex(
                    &tex,
                    160. + i as f32 * 80.,
                    0.,
                    tint,
                    DrawTextureParams {
                        dest_size: Some(vec2(80., 180.)),
                        ..Default::default()
                    },
                );
            }
        });
    };
    let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., 320., 180.));
    set_camera(&camera);
    swatches();
    let native = get_screen_data();
    assert_eq!((native.width as f32, native.height as f32), (sw, sh));
    let half = [128, 144, 144, 255];
    let quarter = [176, 168, 136, 255];
    for x in [0.375, 0.625] {
        expect_color(pixel(&native, x), half);
    }
    expect_color(pixel(&native, 0.875), quarter);
    camera.render_target = Some(rt.clone());
    set_camera(&camera);
    swatches();
    set_default_camera();
    clear_background(BLACK);
    draw_texture_ex(
        &rt.texture,
        0.,
        0.,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(sw, sh)),
            ..Default::default()
        },
    );
    let low = get_screen_data();
    for x in [0.375, 0.625] {
        expect_color(pixel(&low, x), half);
    }
    expect_color(pixel(&low, 0.875), quarter);
    eprintln!(
        "PASS {sw}x{sh} DPI + alpha | control {:?} -> {:?}, line {:?}, note {:?}, faded {:?}",
        pixel(&native, 0.125),
        pixel(&low, 0.125),
        pixel(&low, 0.375),
        pixel(&low, 0.625),
        pixel(&low, 0.875)
    );
    next_frame().await;
}

impl App {
    async fn until_room(&mut self, what: &str, check: impl Fn(&Session) -> bool) {
        let start = Instant::now();
        while !check(&self.multi.session) {
            let s = &self.multi.session;
            assert!(
                start.elapsed() < Duration::from_secs(12),
                "timeout {what}  {:?} {:?} {:?} {:?} {:?}",
                self.scene,
                s.room.phase,
                s.task,
                s.problem,
                self.toast
            );
            self.inspect(1.1).await;
        }
    }
    async fn play_action(&mut self) {
        let p = views::action_plate();
        self.tap(p.cx(), p.cy()).await;
    }
    pub(in crate::app) async fn check_multiplayer(&mut self) {
        assert!(self.temporary);
        check_alpha().await;
        let root = crate::app::check::scratch("opphilon-room-");
        let server = Server::bind("127.0.0.1:0".parse().unwrap(), root.path())
            .unwrap()
            .background()
            .unwrap();
        self.lib.chapter = 0;
        self.lib.deck.reset(0, self.db.chapters.len());
        self.go(Chapters);
        self.tap(662., 558.).await;
        assert_eq!(self.scene, Chapters);
        self.tap(302., 641.).await;
        assert_eq!(self.scene, Online);
        eprintln!("PASS multiplayer left of challenge, previous position inactive");
        self.multi.code.text = "RaCe-0_1".into();
        self.tap(1320., 245.).await;
        assert_eq!(self.multi.address.text, BETA_SERVER);
        assert_eq!(self.multi.code.text, "RaCe-0_1");
        assert!(self.multi.session.link.is_none() && self.multi.session.panel == Panel::None);
        self.play_action().await;
        assert!(self.multi.session.panel == Panel::InsecureHttp);
        assert!(self.multi.session.link.is_none());
        self.multi.session.panel = Panel::None;
        self.multi.address.text = server.addr.to_string();
        eprintln!("PASS beta server preset and HTTP confirmation");
        self.tap(1170., 679.).await;
        assert_eq!(self.multi.mode, Mode::Rotate);
        self.play_action().await;
        self.until_room("create", Session::connected).await;
        assert_eq!(self.multi.session.room.code, "RACE-0_1");
        assert!(self.multi.session.host());
        let peer = Link::open(
            Endpoint::parse(&server.addr.to_string()).unwrap(),
            Request::Enter {
                version: PROTOCOL,
                code: "race-0_1".into(),
                login: None,
                create: None,
                name: "A".into(),
                avatar: 1,
            },
        )
        .unwrap();
        self.until_room("join", |s| s.room.members.len() == 2).await;
        self.inspect(1.2).await;
        let me = self.multi.session.me;
        let first = self.multi.session.rows[&me].target();
        self.tap(319., top() + 53.).await;
        assert!(self.multi.session.rows[&me].target() > first);
        assert_eq!(self.multi.session.room.picker, me);
        self.tap(797., top() + 54.).await;
        assert!(self.multi.session.panel == Panel::Chat);
        self.inspect(1.2).await;
        assert!(!self.multi.session.popup.settled());
        self.until_room("open chat", |s| s.popup.settled()).await;
        self.tap(602., 750.).await;
        assert!(self.multi.session.chat.input.editing());
        self.multi.session.chat.input.text = "测试发言".into();
        self.tap(996., 750.).await;
        self.until_room("chat echo", |s| {
            s.chat.messages.iter().any(|m| m.entry.text == "测试发言")
        })
        .await;
        assert!(self.multi.session.chat.input.text.is_empty());
        for n in 0..3 {
            assert!(peer.chat(format!(
                "消息 {n}  {}",
                "这是一条用于验证自动换行和滚动的房间消息".repeat(6)
            )));
        }
        self.until_room("incoming chat", |s| {
            s.chat
                .messages
                .iter()
                .any(|m| m.entry.text.starts_with("消息 2"))
        })
        .await;
        assert!(self.multi.session.chat.messages.back().unwrap().lines.len() > 1);
        self.multi.session.chat.scroll.teleport(45.);
        assert!(peer.chat("新消息".into()));
        self.until_room("scroll retention", |s| {
            s.chat.messages.iter().any(|m| m.entry.text == "新消息")
        })
        .await;
        assert!(self.multi.session.chat.scroll.pos > 45. && self.multi.session.chat.unread > 0);
        self.tap(1240., 652.).await;
        assert_eq!(self.multi.session.chat.scroll.target(), 0.);
        self.tap(1377., 111.).await;
        assert!(self.multi.session.panel == Panel::Chat && !self.multi.session.popup.settled());
        self.until_room("close chat", |s| s.panel == Panel::None)
            .await;
        eprintln!("PASS animated chat, server echo, multiline scroll, unread and latest");
        self.tap(653., top() + 54.).await;
        assert!(self.multi.session.panel == Panel::Control);
        self.until_room("open settings", |s| s.popup.settled())
            .await;
        self.tap(744., 710.).await;
        self.until_room("close settings", |s| s.panel == Panel::None)
            .await;
        self.play_action().await;
        assert!(self.multi.session.screen == Screen::Server);
        self.inspect(1.2).await;
        self.play_action().await;
        self.until_room("choose", |s| s.room.pick.is_some() && s.task.is_none())
            .await;
        self.play_action().await;
        self.until_room("receive", |s| s.media.is_some()).await;
        let m = self.multi.session.media.as_ref().unwrap();
        let audio = m.local.song.audio.clone();
        let chart = m.local.song.charts[0].path.clone();
        let digest = m.fingerprint.clone();
        assert!(Path::new(&audio).is_file() && Path::new(&chart).is_file());
        self.play_action().await;
        self.until_room("ready", Session::ready).await;
        let notes = self.multi.session.room.notes;
        let ready = Action::Ready {
            fingerprint: digest,
            notes,
            length_ms: 12000,
        };
        peer.act(&self.multi.session.room, ready.clone());
        self.until_room("both ready", |s| s.room.ready()).await;
        self.play_action().await;
        self.until_room("start animation", |s| s.start_cue.is_some()).await;
        assert!(self.wipe.is_some());
        while self.multi.session.start_cue.is_some_and(|t| t.elapsed() < Duration::from_millis(100)) {
            self.inspect(1.1).await;
        }
        clear_background(BLACK);
        begin_pointer(motion::idle_position(), false, false, false);
        self.draw();
        screenshot("online-start");
        next_frame().await;
        self.until_room("begin", |s| s.played == 1).await;
        assert_eq!(self.scene, Game);
        assert!(!self.stage.auto && self.stage.online);
        eprintln!("PASS create, join, resort, settings, pick, transfer, ready and direct start");
        peer.act(
            &self.multi.session.room,
            Action::Finish(Score {
                perfect: notes,
                max_combo: notes,
                ..Default::default()
            }),
        );
        self.stage.time = self.stage.length + 0.08;
        self.inspect(1.1).await;
        assert_eq!(self.scene, Online);
        assert!(!Path::new(&audio).exists() && !Path::new(&chart).exists());
        self.until_room("results", |s| s.room.phase == Phase::Results)
            .await;
        assert_eq!(self.multi.session.room.rank(me), Some(2));
        self.until_room("round log", |s| {
            s.chat
                .messages
                .iter()
                .any(|m| m.entry.text.contains("第 1 局排名"))
        })
        .await;
        assert_ne!(self.multi.session.room.picker, me);
        self.tap(477., top() + 54.).await;
        assert_eq!(self.scene, Results);
        self.inspect(1.4).await;
        self.tap(canvas_right() - 60., bottom() - 51.).await;
        assert_eq!(self.scene, Online);
        self.play_action().await;
        self.until_room("download replay", Session::ready).await;
        let replay = self
            .multi
            .session
            .media
            .as_ref()
            .unwrap()
            .local
            .song
            .audio
            .clone();
        assert_ne!(audio, replay);
        peer.act(&self.multi.session.room, ready);
        self.until_room("replay", |s| s.played == 2).await;
        assert_eq!(self.scene, Game);
        self.online_exit();
        self.online_exit();
        assert_eq!(self.scene, Online);
        assert!(!Path::new(&replay).exists());
        peer.act(&self.multi.session.room, Action::Forfeit);
        self.until_room("forfeit", |s| s.room.phase == Phase::Results)
            .await;
        self.multi.session.send(Action::Back);
        self.until_room("back", |s| s.room.phase == Phase::Lobby)
            .await;
        assert!(self.multi.session.room.pick.is_none());
        self.close_room();
        assert!(!self.multi.active());
        eprintln!(
            "PASS results, personal report, rotation, redownload, rematch, forfeit and cleanup"
        );
    }
}
