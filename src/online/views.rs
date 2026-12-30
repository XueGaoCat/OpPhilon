//! Lobby, room, selection hand-off and post-match views for friend rooms.
//! All networking runs in `transport`/`sync`; this module only draws and
//! translates gestures into room actions.
use super::*;
use library::{INFO, TOOLBAR, cover_panel, labelled_arrow};
mod animation;
mod home;
mod lobby;
mod messages;
mod panels;
mod preview;
pub(super) use animation::Popup;

#[derive(Clone)]
enum Do {
    Connect,
    ConnectInsecure,
    Open(Panel),
    DiscardOffer,
    Back,
    CancelUpload,
    CancelConnect,
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    StartHost,
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    StopHost,
    Leave,
    TransferLeave(Id),
    Browse,
    Download,
    Ready,
    CancelReady,
    Rest,
    Idle,
    Upload,
    Replay,
    Personal,
    Send(Action),
    Copy(String),
    OpenQqGroup(String),
}

fn megabytes(bytes: u64) -> String {
    if bytes == 0 {
        "0 MB".into()
    } else if bytes < 1024 * 1024 {
        format!("{:.0} KB", bytes as f32 / 1024.)
    } else {
        format!("{:.1} MB", bytes as f32 / 1048576.)
    }
}

fn level_text(level: f32) -> String {
    if level <= 0. {
        "?".into()
    } else if (level.fract()).abs() < 0.05 {
        format!("{:.0}", level)
    } else {
        format!("{:.1}", level)
    }
}

fn code_text(raw: &str, group: usize) -> String {
    let mut out = String::with_capacity(raw.len() + raw.len() / group.max(1));
    for (i, c) in raw.chars().enumerate() {
        if i > 0 && i % group.max(1) == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

fn pair_code(raw: &str) -> String {
    let chars = raw.chars().collect::<Vec<_>>();
    if chars.len() == 8 {
        format!(
            "{}-{}",
            chars[..4].iter().collect::<String>(),
            chars[4..].iter().collect::<String>()
        )
    } else {
        raw.to_owned()
    }
}

pub(super) fn source_name(pick: &Pick) -> &'static str {
    match pick.source {
        Source::Server(_) => "服务器曲库",
        Source::Pack { .. } => "服务器分包",
        Source::Phira(_) => "Phira",
        Source::Custom(_) => "自定义谱面",
        Source::Local { .. } => "本机同谱",
    }
}

pub(super) fn source_line(pick: &Pick) -> String {
    match &pick.source {
        Source::Phira(id) if pick.bytes > 0 => format!("Phira #{id} · {}", megabytes(pick.bytes)),
        Source::Phira(id) => format!("Phira #{id} · 成员直连 Phira"),
        Source::Local { .. } => source_name(pick).into(),
        _ if pick.bytes > 0 => format!("{} · {}", source_name(pick), megabytes(pick.bytes)),
        _ => source_name(pick).into(),
    }
}

fn avatar_name(db: &Data, index: u32) -> &str {
    if db.avatars.is_empty() {
        "AllSong"
    } else {
        &db.avatars[(index as usize) % db.avatars.len()]
    }
}
pub(super) fn action_plate() -> Plate {
    let scale = 1. + 0.18 * tablet();
    Plate::top(
        crate::ui::canvas_right() - 162. * scale,
        bottom() - 182.7 * scale,
        209. * scale,
        125. * scale,
    )
}

/// The single big white action at the bottom-right. Mirrors the selector.
pub(super) fn action(label: &str, interactive: bool, enabled: bool) -> bool {
    let p = action_plate();
    p.fill(a(
        WHITE,
        if enabled {
            if interactive && p.hover() { 0.92 } else { 1. }
        } else {
            0.39
        },
    ));
    middle(
        label,
        p.cx(),
        p.cy(),
        27. * (1. + 0.18 * tablet()).min(1.5),
        (p.w - 50.).max(80.),
        a(INK, if enabled { 1. } else { 0.55 }),
    );
    interactive && enabled && (p.clicked() || key(KeyCode::Enter) || key(KeyCode::KpEnter))
}
/// The sort strip shared by the local/library selector toolbar and the server
/// catalogue. It only mutates `order`/`reverse`; callers re-sort afterwards.
pub(super) fn sort_bar(
    bar: Plate,
    order: &mut usize,
    reverse: &mut bool,
    labels: &[&str],
    interactive: bool,
) {
    if labels.is_empty() {
        return;
    }
    label("排序方式", bar.x + 30., bar.y + 30., 17., WHITE);
    let arrow = bar.col(0., 56.);
    let cycle = bar.col(56., 128.);
    if interactive && arrow.hover() {
        arrow.fill(a(WHITE, 0.07));
    }
    if interactive && cycle.hover() {
        cycle.fill(a(WHITE, 0.07));
    }
    labelled_arrow(bar.x + 33., bar.y + 62., *reverse);
    label(
        labels[*order % labels.len()],
        bar.x + 62.,
        bar.y + 62.,
        23.,
        WHITE,
    );
    if interactive {
        if arrow.clicked() {
            *reverse = !*reverse;
        } else if cycle.clicked() || key(KeyCode::Tab) {
            *order = (*order + 1) % labels.len();
        }
    }
}
fn ordered_members(room: &Room, order: usize, reverse: bool) -> Vec<Id> {
    let mut ids = room.members.iter().map(|m| m.id).collect::<Vec<_>>();
    let rank = |m: &Member| -> u8 {
        if !m.online {
            6
        } else {
            match m.status {
                Status::Ready => 0,
                Status::Loading => 1,
                Status::Downloading(_) => 2,
                Status::Missing => 3,
                Status::Idle => 4,
                Status::Rest => 5,
            }
        }
    };
    ids.sort_by(|&a, &b| {
        let (Some(ma), Some(mb)) = (room.member(a), room.member(b)) else {
            return a.cmp(&b);
        };
        let ord = match order {
            1 => ma.name.to_lowercase().cmp(&mb.name.to_lowercase()),
            2 => rank(ma).cmp(&rank(mb)),
            _ => ma.id.cmp(&mb.id),
        };
        let ord = if reverse { ord.reverse() } else { ord };
        ord.then_with(|| ma.id.cmp(&mb.id))
    });
    ids
}

fn choice(p: Plate, text: &str, selected: bool, active: bool) -> bool {
    let hot = active && p.hover();
    p.fill(if selected {
        WHITE
    } else {
        a(BLACK, if hot { 0.68 } else { 0.38 })
    });
    p.caption(
        text,
        24.,
        if selected {
            INK
        } else {
            a(WHITE, if active { 1. } else { 0.55 })
        },
    );
    active && p.clicked()
}
fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Rotate => "轮流选曲",
        Mode::Host => "房主选曲",
    }
}
pub(super) fn chart_label(p: &Pick) -> String {
    let branch = match &p.source {
        Source::Pack { branch, .. } | Source::Local { branch, .. } => {
            branch.and_then(|i| data::RANDOM_LETTERS.get(i as usize))
        }
        _ => None,
    };
    match branch {
        Some(l) => format!("{}   /   {l}", p.title),
        None => p.title.clone(),
    }
}
pub(super) fn installed_art<'a>(db: &'a Data, pick: &Pick) -> Option<(&'a str, &'a str)> {
    match &pick.source {
        Source::Pack { song, chart, .. } | Source::Local { song, chart, .. } => {
            let s = db.songs.iter().find(|s| &s.id == song)?;
            let d = s.diff(chart);
            Some((s.art(d), s.backdrop(d)))
        }
        Source::Server(_) if pick.composer.starts_with("OpPhilon   /   ") => {
            Some(("AllSong", "AllSongBlur"))
        }
        _ => None,
    }
}
impl App {
    pub(in crate::app) fn online_screen(&mut self) {
        let s = &mut self.multi.session;
        s.popup.advance(s.panel, get_frame_time());
        if !self.multi.active() {
            self.online_home(self.multi.session.link.is_some());
            return;
        }
        if self.multi.session.start_cue.is_some() {
            self.room_start();
            return;
        }
        match self.multi.session.screen {
            Screen::Server => self.room_catalog(),
            Screen::Scores => self.room_view(true),
            Screen::Home | Screen::Room => self.room_view(false),
        }
    }

    fn run_do(&mut self, do_: Do) {
        match do_ {
            Do::Open(panel) => {
                self.multi.session.panel = panel;
                self.multi.session.popup = Popup::default();
                self.sound("Tap1");
                cancel_pointer();
            }
            Do::DiscardOffer => self.multi.session.offer = None,
            Do::Back => {
                self.sound("Tap2");
                self.go(Chapters);
            }
            Do::CancelUpload => {
                self.multi.session.send(Action::CancelUpload);
                self.multi.session.offer = None;
                self.multi.session.cancel();
            }
            Do::Connect => {
                if self.multi.session.link.is_some() {
                    return;
                }
                if Endpoint::parse(&self.multi.address.text).is_ok_and(|e| e.insecure) {
                    self.multi.session.panel = Panel::InsecureHttp;
                    self.multi.session.popup = Popup::default();
                    self.sound("Tap1");
                    cancel_pointer();
                    return;
                }
                self.multi.session.panel = Panel::None;
                self.sound("Tap1");
                if let Err(e) = self.connect_room() {
                    self.notice(e);
                }
            }
            Do::ConnectInsecure => {
                if self.multi.session.link.is_some() {
                    return;
                }
                self.multi.session.panel = Panel::None;
                self.sound("Tap1");
                if let Err(e) = self.connect_room() {
                    self.notice(e);
                }
            }
            Do::CancelConnect => {
                self.sound("Tap2");
                self.close_room();
            }
            #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
            Do::StartHost => {
                self.sound("Tap1");
                self.local_host();
            }
            #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
            Do::StopHost => {
                self.sound("Tap2");
                self.multi.host = None;
                self.multi.local_addr.clear();
                self.multi.session.panel = Panel::None;
                if self.multi.active() {
                    self.close_room();
                }
                self.notice("本机房间服务已关闭");
            }
            Do::Leave => {
                self.sound("Tap2");
                self.close_room();
            }
            Do::TransferLeave(id) => {
                let s = &mut self.multi.session;
                s.send(Action::Transfer(id));
                self.sound("Tap2");
                self.close_room();
            }
            Do::Browse => {
                self.sound("Tap1");
                self.browse_room();
            }
            Do::Download => {
                self.sound("Tap1");
                self.room_download();
            }
            Do::Ready => {
                self.sound("Tap1");
                self.online_ready();
            }
            Do::CancelReady => {
                self.sound("Tap2");
                self.cancel_ready();
            }
            Do::Rest => {
                self.sound("Tap2");
                self.cancel_ready();
                self.multi.session.send(Action::Status(Status::Rest));
            }
            Do::Idle => {
                self.sound("Tap1");
                self.multi.session.send(Action::Status(Status::Idle));
            }
            Do::Upload => {
                self.sound("Tap1");
                self.send_offer();
            }
            Do::Replay => self.online_replay(),
            Do::Personal => {
                if self.stage.online && !self.stage.results.is_empty() {
                    self.sound("Tap1");
                    self.go(Results);
                }
            }
            Do::Send(action) => {
                if !matches!(action, Action::Start) {
                    self.sound("Tap1");
                }
                self.multi.session.send(action);
            }
            Do::Copy(text) => {
                miniquad::window::clipboard_set(&text);
                self.sound("Tap1");
                self.notice("已复制到剪贴板");
            }
            Do::OpenQqGroup(url) => {
                if !announcements::open_link(url.into()) {
                    self.notice("无法打开浏览器");
                }
            }
        }
    }

    fn invite_text(&self) -> String {
        let h = &self.multi;
        let target = if !h.local_addr.is_empty()
            && (h.address.text.contains("127.0.0.1") || h.address.text.contains("localhost"))
        {
            h.local_addr.as_str()
        } else {
            h.address.text.as_str()
        };
        format!(
            "OpPhilon 多人房间  {}  （服务器 {}）",
            h.session.room.code, target
        )
    }

    fn online_replay(&mut self) {
        let mut start = false;
        let mut missing = false;
        {
            let s = &mut self.multi.session;
            if !s.retry && s.media.is_none() {
                let downloadable = s
                    .room
                    .pick
                    .as_ref()
                    .is_some_and(|p| !matches!(p.source, Source::Local { .. }));
                if downloadable {
                    s.replay_after_download = true;
                    start = s.task.is_none();
                } else {
                    missing = true;
                }
            }
        }
        if missing {
            self.sound("Tap6");
            self.notice("本机缺少这张谱面，无法再来一局");
        } else if self.multi.session.media.is_some() {
            self.sound("Tap1");
            self.online_ready();
        } else if start {
            self.sound("Tap1");
            self.room_download();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_grouped_for_display_only() {
        assert_eq!(code_text("K7M4QH", 3), "K7M 4QH");
        assert_eq!(code_text("AB", 3), "AB");
        assert_eq!(pair_code("J4PVK7FM"), "J4PV-K7FM");
    }

    #[test]
    fn source_names_cover_every_origin() {
        let pick = |source| Pick {
            source,
            title: "T".into(),
            composer: "C".into(),
            difficulty: "IN".into(),
            level: 14.,
            bytes: 1024 * 1024,
            fingerprint: "0".repeat(64),
        };
        assert_eq!(
            source_name(&pick(Source::Server("a".repeat(64)))),
            "服务器曲库"
        );
        assert_eq!(source_name(&pick(Source::Phira(1))), "Phira");
        assert_eq!(
            source_name(&pick(Source::Custom("b".repeat(64)))),
            "自定义谱面"
        );
        assert_eq!(
            source_name(&pick(Source::Local {
                song: "s".into(),
                chart: "IN".into(),
                branch: None
            })),
            "本机同谱"
        );
        assert!(source_line(&pick(Source::Server("a".repeat(64)))).contains("1.0 MB"));
        assert!(source_line(&pick(Source::Phira(7))).contains("#7"));
    }

    #[test]
    fn member_sort_is_display_only_and_moves_the_local_row() {
        let member = |id, name: &str, status| Member {
            id,
            name: name.into(),
            online: true,
            status,
            ..Default::default()
        };
        let room = Room {
            members: vec![
                member(1, "Mori", Status::Idle),
                member(2, "Kite", Status::Ready),
                member(3, "Pigeon", Status::Missing),
                member(4, "Zed", Status::Rest),
            ],
            ..Default::default()
        };
        assert_eq!(ordered_members(&room, 0, false), vec![1, 2, 3, 4]);
        assert_eq!(ordered_members(&room, 0, true), vec![4, 3, 2, 1]);
        assert_eq!(ordered_members(&room, 1, false), vec![2, 1, 3, 4]);
        assert_eq!(ordered_members(&room, 1, true), vec![4, 3, 1, 2]);
        assert_eq!(ordered_members(&room, 2, false), vec![2, 3, 1, 4]);
        // The server seat order is untouched; "me" simply moves in the view.
        assert_eq!(
            ordered_members(&room, 1, false)
                .iter()
                .position(|&id| id == 3),
            Some(2)
        );
        assert_eq!(
            room.members.iter().map(|m| m.id).collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
    }
}
