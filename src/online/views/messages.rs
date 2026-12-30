//! Room log. The frame, clipped list, buttons and input use the same 15°
//! parallelogram and pointer math as the song selector.
use super::*;
use crate::app::online::chat::{Chat, LINE, TEXT_SIZE, TEXT_WIDTH};
use opphilon_room::LogKind;

const PANEL: Plate = Plate::new(166., 68., 1268., 764.);
const LIST_WIDTH: f32 = 972.;

fn log_list(chat: &mut Chat, p: Plate, me: Id, active: bool) {
    p.fill(a(BLACK, 0.54));
    let height = chat.messages.iter().map(|m| m.height()).sum::<f32>();
    let viewport = p.h - 18.;
    let limit = (height - viewport).max(0.);
    let scroll = &mut chat.scroll;
    if active {
        if pressed() && p.contains(pointer_start()) {
            scroll.start();
        }
        if scroll.tracking {
            scroll.drag(drag().y, get_frame_time(), limit);
            if released() || !down() {
                scroll.release(limit, 0.23, 0.);
            }
        }
        let delta = step();
        if delta != 0 {
            scroll.to((scroll.target() - delta as f32 * LINE * 2.6).clamp(0., limit));
        }
        if key(KeyCode::Home) {
            scroll.to(limit);
        }
        if key(KeyCode::End) {
            scroll.to(0.);
        }
    } else if scroll.tracking {
        scroll.release(limit, 0., 0.);
    }
    if !scroll.tracking && scroll.target() > limit {
        scroll.to(limit);
    }
    scroll.tick(get_frame_time());
    let mut start = p.y + 9. - limit + scroll.pos;
    clip_rows(p.y + 2., p.y + p.h - 2., || {
        for message in &chat.messages {
            let h = message.height();
            if start >= p.y + p.h {
                break;
            }
            if start + h > p.y {
                let e = &message.entry;
                let row = p.row(start, h);
                let (tag, color) = match &e.kind {
                    LogKind::Chat { from, .. } if *from == me => ("我".to_owned(), CYAN_LIGHT),
                    LogKind::Chat { from, name } => (format!("{name}  #{from}"), WHITE),
                    LogKind::Notice => ("系统".into(), a(WHITE, 0.68)),
                    LogKind::Round => ("对局".into(), CYAN_LIGHT),
                    LogKind::Result => ("成绩".into(), SUN),
                };
                if matches!(e.kind, LogKind::Round) {
                    row.fill(a(CYAN_LIGHT, 0.10));
                }
                if matches!(e.kind, LogKind::Result) {
                    row.col(0., 3.5).fill(SUN);
                }
                let y = start + 8. + LINE * 0.5;
                let time = format!("{:02}:{:02}", e.second / 60, e.second % 60);
                let x = p.left(y);
                fit(&time, x + 22., y, 16., 63., a(WHITE, 0.58));
                trimmed(&tag, x + 105., y, 19., 161., color);
                for (j, line) in message.lines.iter().enumerate() {
                    let y = y + LINE * j as f32;
                    let c = if matches!(e.kind, LogKind::Chat { .. } | LogKind::Result) {
                        WHITE
                    } else {
                        color
                    };
                    fit(line, p.left(y) + 279., y, TEXT_SIZE, TEXT_WIDTH, c);
                }
                row.row(start + h - 0.9, 0.9).fill(a(WHITE, 0.08));
            }
            start += h;
        }
    });
    if height > viewport {
        let thumb = (viewport / height * viewport).max(24.);
        let y = p.y + 9. + (viewport - thumb) * (1. - (scroll.pos / limit).clamp(0., 1.));
        p.row(y, thumb).col(p.w - 9., 3.).fill(a(WHITE, 0.62));
    }
    if scroll.pos.abs() < 1. && scroll.target() == 0. {
        chat.unread = 0;
    }
}

impl App {
    pub(super) fn chat_panel(&mut self) -> Option<Do> {
        let p = PANEL;
        p.shadow(22., 0.54);
        p.fill(Color::new(0.071, 0.084, 0.106, 0.99));
        let s = &mut self.multi.session;
        let head = p.row(p.y, 88.);
        head.col(0., 7.).fill(CYAN_LIGHT);
        label("房间消息", head.x + 38., head.cy(), 36., WHITE);
        let code = if s.hide_code {
            "••••••".into()
        } else {
            code_text(&s.room.code, 3)
        };
        trimmed(
            &format!("房间码   {code}"),
            head.x + 270.,
            head.cy(),
            22.,
            415.,
            a(WHITE, 0.79),
        );
        let tools = head.col(1025., 220.);
        let log = p.row(p.y + 88., 535.).col(23., LIST_WIDTH);
        let input = p.row(p.y + 650., 76.).col(23., LIST_WIDTH);
        let btn = input.col(804., 168.);
        let was_editing = s.chat.input.editing();
        let enter = key(KeyCode::Enter) || key(KeyCode::KpEnter);
        let text = input.col(0., 792.);
        let connected = !s.retry && s.link.is_some();
        let sending = s.chat.sending();
        if sending {
            text.fill(a(WHITE, 0.12));
            trimmed(
                &s.chat.input.text,
                text.x + 22.,
                text.cy(),
                23.,
                text.w - 44.,
                WHITE,
            );
        } else {
            s.chat
                .input
                .field(text, "发送房间消息…", "输入房间消息（最多 128 字）", false);
        }
        let submit = choice(
            btn,
            if sending { "" } else { "发送" },
            true,
            connected && !sending && !s.chat.input.text.trim().is_empty(),
        ) || enter && was_editing && !sending && connected;
        if sending {
            animation::loading(btn.cx(), btn.cy(), 0.88, INK, self.page_time);
        }
        let typing = was_editing || s.chat.input.editing();
        log_list(&mut s.chat, log, s.me, !typing);
        let info = p.row(p.y + 730., 30.).col(23., LIST_WIDTH);
        let hint = if s.retry {
            "正在重连，草稿会保留"
        } else if s.chat.moderated {
            "本服已启用发言审核，发送时将提交消息正文"
        } else {
            "消息仅对本房间成员可见，房间解散后清除"
        };
        label(hint, info.x + 15., info.cy(), 16., a(WHITE, 0.64));
        let count = s.chat.input.text.chars().count();
        right(
            &format!("{count} / 128"),
            info.x + info.w - 20.,
            info.cy(),
            16.,
            a(WHITE, 0.64),
        );
        let rail = |i: usize| p.row(p.y + 88. + i as f32 * 89., 78.).col(1016., 228.);
        let mut command = None;
        let scores = s.screen == Screen::Scores;
        let (action_name, action) = super::lobby::primary(s, scores);
        if choice(rail(0), action_name, true, !typing && action.is_some()) {
            command = action;
        }
        if choice(rail(1), "成员列表", false, !typing) {
            command = Some(Do::Open(Panel::None));
        }
        if choice(rail(2), "房间设置", false, !typing) {
            command = Some(Do::Open(Panel::Control));
        }
        if choice(rail(3), "离开房间", false, !typing) {
            command = Some(Do::Open(Panel::Leave));
        }
        let latest = p.row(p.y + 545., 78.).col(1016., 228.);
        let unread = s.chat.unread;
        let bottom = if unread == 0 {
            "回到最新".to_string()
        } else {
            format!("新消息  {unread}")
        };
        if choice(latest, &bottom, unread != 0, !typing) {
            s.chat.scroll.to(0.);
        }
        if choice(tools, "关闭", false, !typing)
            || !typing && (escape() || pressed() && !p.contains(pointer_start()))
        {
            command = Some(Do::Open(Panel::None));
        }
        if submit {
            if let Some(link) = s.link.as_ref()
                && let Err(e) = s.chat.submit(link)
            {
                self.notice(e);
            }
            return None;
        }
        command
    }
}
