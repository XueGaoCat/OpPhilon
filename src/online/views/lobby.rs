//! The left column is one moving song-selector lane. A seat's identity
//! controls its appearance. Sorting only chooses its destination.
use super::*;

fn seat_order(s: &Session, scores: bool) -> Vec<Id> {
    if !scores {
        return ordered_members(&s.room, s.member_order, s.member_reverse);
    }
    let mut ids = s.room.members.iter().map(|m| m.id).collect::<Vec<_>>();
    let rank = s.room.ranked();
    let m = |id: Id| s.room.member(id).unwrap();
    match s.score_order {
        1 => ids.sort_by(|a, b| m(*b).score.accuracy().total_cmp(&m(*a).score.accuracy())),
        2 => ids.sort_by_key(|id| std::cmp::Reverse(m(*id).score.max_combo)),
        3 => ids.sort_by_cached_key(|id| m(*id).name.to_lowercase()),
        _ => ids.sort_by_key(|id| rank.iter().position(|p| p.id == *id).unwrap_or(usize::MAX)),
    }
    if s.score_reverse {
        ids.reverse();
    }
    ids.sort_by_key(|id| !m(*id).playing);
    ids
}

pub(super) fn state(m: &Member, s: &Session, scores: bool) -> (String, Color) {
    if scores || matches!(s.room.phase, Phase::Playing { .. }) && s.start_cue.is_none() {
        if !m.playing {
            return ("休息中".into(), a(WHITE, 0.6));
        }
        if m.dnf {
            return ("中途退出".into(), SUN);
        }
        if m.finished || scores {
            return (
                format!("{:07}", m.score.points(s.room.notes)),
                if m.finished { WHITE } else { CYAN_LIGHT },
            );
        }
        if m.online {
            return ("游玩中".into(), CYAN_LIGHT);
        }
    }
    if !m.online {
        return ("断线".into(), SUN);
    }
    if s.room.upload.as_ref().is_some_and(|u| u.by == m.id) {
        return ("上传中".into(), CYAN_LIGHT);
    }
    match m.status {
        Status::Rest => ("休息中".into(), a(WHITE, 0.65)),
        Status::Missing => ("缺少谱面".into(), SUN),
        Status::Ready => ("已准备".into(), CYAN_LIGHT),
        Status::Downloading(p) => (format!("{p}%"), CYAN_LIGHT),
        Status::Loading => ("加载中".into(), CYAN_LIGHT),
        Status::Idle if s.room.pick.is_none() && s.room.picker == m.id => {
            ("选曲中".into(), CYAN_LIGHT)
        }
        Status::Idle => ("未准备".into(), a(WHITE, 0.84)),
    }
}
pub(super) fn role(room: &Room, m: &Member) -> &'static str {
    match (m.id == room.host, m.id == room.picker) {
        (true, true) if room.mode == Mode::Rotate => "房主  /  本轮选曲",
        (true, _) => "房主",
        (_, true) => "本轮选曲",
        _ => "成员",
    }
}

fn members(s: &mut Session, db: &Data, scores: bool, interactive: bool) -> Option<Do> {
    let lane = Plate::top(225., 0., 563., H);
    let first = top() + 105.;
    lane.row(first, bottom() - first).fill(a(BLACK, 0.29));
    let heading = lane.row(117., 51.);
    label(
        if scores {
            "本局排名"
        } else {
            "房间成员"
        },
        heading.x + 26.,
        heading.cy(),
        23.,
        WHITE,
    );
    let count = if scores {
        format!("第 {} 局", s.room.round)
    } else {
        format!("{} / 4", s.room.members.len())
    };
    right(
        &count,
        heading.x + heading.w - 38.,
        heading.cy(),
        20.,
        a(WHITE, 0.83),
    );
    let ids = seat_order(s, scores);
    let mut command = None;
    s.rows.retain(|id, _| ids.contains(id));
    let delta = get_frame_time().min(0.08);
    let mut moving = false;
    for (i, &id) in ids.iter().enumerate() {
        let target = 249. + i as f32 * 117.;
        let motion = s
            .rows
            .entry(id)
            .or_insert_with(|| motion::Scroll::at(target));
        if motion.target() != target {
            motion.to(target);
        }
        motion.tick(delta);
        moving |= motion.moving();
    }
    let allow = interactive && !moving;
    for &id in ids
        .iter()
        .filter(|&&id| id != s.me)
        .chain(ids.iter().filter(|&&id| id == s.me))
    {
        let Some(m) = s.room.member(id) else {
            continue;
        };
        let y = s.rows[&id].pos;
        let me = id == s.me;
        let row = if me {
            lane.row(y - 60., 120.)
        } else {
            lane.row(y - 49., 98.)
        };
        let (status, color) = state(m, s, scores);
        let place = s
            .room
            .rank(id)
            .map(|n| n.to_string())
            .unwrap_or_else(|| "–".into());
        let score_detail = if m.finished || m.playing && !m.dnf {
            format!(
                "{:.2}%     {} Combo",
                m.score.accuracy() * 100.,
                m.score.max_combo
            )
        } else {
            role(&s.room, m).to_owned()
        };
        if me {
            let p = row.col(-9.5, 585.);
            p.fill(a(BLACK, 0.6));
            let chip = p.col(445., 124.6).row(y - 65.83, 131.66);
            chip.shadow(15., 0.45);
            chip.fill(WHITE);
            trimmed(&m.name, p.x + 38., y - 15., 46., 383., WHITE);
            if scores {
                trimmed(
                    &format!("{status}    {score_detail}"),
                    p.x + 28.,
                    y + 31.,
                    23.,
                    388.,
                    color,
                );
                center(&place, chip.cx() + 2., y - 8., 58., INK);
                center("我", chip.cx(), y + 30., 20., INK);
            } else {
                trimmed(
                    &format!("{}    /    {} ms", role(&s.room, m), s.rtt),
                    p.x + 28.,
                    y + 31.,
                    22.,
                    387.,
                    WHITE,
                );
                center("我", chip.cx() + 2., y - 12., 43., INK);
                middle(
                    &status,
                    chip.cx() - 4.,
                    y + 29.,
                    21.,
                    107.,
                    if m.status == Status::Ready {
                        color_u8!(0, 114, 151, 255)
                    } else {
                        INK
                    },
                );
            }
        } else {
            if allow && row.hover() {
                row.fill(a(WHITE, 0.09));
            }
            let avatar = row.col(11., 119.).row(y - 37., 74.);
            avatar.cover(
                avatar_name(db, m.avatar),
                a(WHITE, if m.online { 1. } else { 0.55 }),
            );
            trimmed(&m.name, row.x + 155., y - 15., 30., 230., WHITE);
            let detail = if scores {
                format!("#{place}    {score_detail}")
            } else {
                role(&s.room, m).into()
            };
            trimmed(&detail, row.x + 146., y + 21., 18., 250., a(WHITE, 0.74));
            middle(
                &status,
                row.x + 468.,
                y,
                if scores { 27. } else { 25. },
                148.,
                color,
            );
        }
        if allow && row.clicked() {
            command = Some(Do::Open(Panel::Member(id)));
        }
    }
    if scores {
        let p = lane.row(719., 65.);
        p.fill(a(BLACK, 0.48));
        let mine = s.member().filter(|m| m.finished);
        let text = if let Some(me) = mine {
            let lead = s
                .room
                .ranked()
                .first()
                .map_or(0, |m| m.score.points(s.room.notes));
            let diff = lead.saturating_sub(me.score.points(s.room.notes));
            if diff == 0 {
                "本局第 1 名".into()
            } else {
                format!("距第 1 名   {diff}   分")
            }
        } else if s.member().is_some_and(|v| v.dnf) {
            "本局未完成".into()
        } else {
            "等待其他玩家".into()
        };
        p.caption(&text, 23., WHITE);
    } else if ids.len() < 4 && s.room.phase == Phase::Lobby {
        let p = lane.row(249. + 117. * ids.len() as f32 - 43., 86.);
        if allow && p.hover() {
            p.fill(a(WHITE, 0.09));
        }
        let x = p.x + 71.;
        draw_line(x - 12., p.cy(), x + 12., p.cy(), 2., WHITE);
        draw_line(x, p.cy() - 12., x, p.cy() + 12., 2., WHITE);
        label("邀请好友", p.x + 145., p.cy(), 27., a(WHITE, 0.82));
        if allow && p.clicked() {
            command = Some(Do::Copy(String::new()));
        }
    }
    command
}

fn status_line(s: &Session, scores: bool) -> String {
    if s.retry {
        return "连接中断，正在重连…".into();
    }
    if let Some(u) = &s.room.upload {
        return format!("{} 正在上传   {}%", s.room.name(u.by), u.percent);
    }
    if let Some(problem) = s.problem.as_ref() {
        return problem.clone();
    }
    if let Some(task) = s.task {
        return match task {
            Task::Locate => "正在核对本机谱面".into(),
            Task::Receive => format!("正在接收   {}%", s.progress()),
            Task::Prepare => "正在准备谱面和音频".into(),
            Task::Offer => "正在核对分享文件".into(),
            Task::Send => "正在上传".into(),
        };
    }
    let n = s
        .room
        .members
        .iter()
        .filter(|m| m.status != Status::Rest)
        .count();
    let ready = s
        .room
        .members
        .iter()
        .filter(|m| m.status == Status::Ready)
        .count();
    if scores {
        return if s.room.phase == Phase::Results {
            format!("再来一局   {ready} / {n}    全员同意后开始")
        } else {
            "正在等待其他玩家完成本局".into()
        };
    }
    if s.rest() {
        return "本局休息中".into();
    }
    if s.room.pick.is_none() {
        return if s.picker() {
            "轮到你选曲".into()
        } else {
            format!("等待 {} 选曲", s.room.name(s.room.picker))
        };
    }
    if s.media.is_none() {
        return "本机缺少本局版本".into();
    }
    if n < 2 {
        return "邀请一位好友即可开始".into();
    }
    if s.room.ready() {
        return if s.host() {
            "全员已准备".into()
        } else {
            "等待房主开始".into()
        };
    }
    if s.ready()
        && let Some(m) = s
            .room
            .members
            .iter()
            .find(|m| !matches!(m.status, Status::Ready | Status::Rest))
    {
        return format!("等待 {}  准备    {ready} / {n}", m.name);
    }
    format!("已准备   {ready} / {n}")
}

pub(super) fn primary(s: &Session, scores: bool) -> (&'static str, Option<Do>) {
    if s.retry {
        return ("重连中", None);
    }
    if matches!(s.room.phase, Phase::Playing { .. }) {
        return ("游玩中", None);
    }
    if let Some(upload) = &s.room.upload {
        return if s.me == upload.by || s.host() {
            ("取消上传", Some(Do::CancelUpload))
        } else {
            ("上传中", None)
        };
    }
    if let Some(task) = s.task {
        return match task {
            Task::Receive => ("取消下载", Some(Do::CancelReady)),
            Task::Prepare => ("取消准备", Some(Do::CancelReady)),
            Task::Send => ("取消上传", Some(Do::CancelUpload)),
            _ => ("核对中", None),
        };
    }
    if scores {
        return if s.ready() || s.prepared.is_some() {
            ("取消同意", Some(Do::CancelReady))
        } else {
            ("再来一局", Some(Do::Replay))
        };
    }
    if s.rest() {
        return ("加入本局", Some(Do::Idle));
    }
    if s.room.pick.is_none() {
        return if s.picker() {
            ("选曲", Some(Do::Browse))
        } else {
            ("提议曲目", Some(Do::Browse))
        };
    }
    if s.media.is_none() {
        let local = s
            .room
            .pick
            .as_ref()
            .is_some_and(|v| matches!(v.source, Source::Local { .. }));
        return (
            if local {
                "重新核对"
            } else if s.problem.is_some() {
                "重新获取"
            } else {
                "获取谱面"
            },
            Some(Do::Download),
        );
    }
    if s.host() && s.room.ready() && s.prepared.is_some() {
        return ("开始", Some(Do::Send(Action::Start)));
    }
    if s.ready() || s.prepared.is_some() {
        return ("取消准备", Some(Do::CancelReady));
    }
    ("准备", Some(Do::Ready))
}

fn cover<'a>(s: &'a Session, db: &'a Data) -> Option<(&'a str, &'a str)> {
    if let Some(media) = &s.media {
        let v = &media.local;
        if !v.song.art(v.diff).is_empty() {
            return Some((v.song.art(v.diff), v.song.backdrop(v.diff)));
        }
    }
    if let Some((name, blur)) = &s.last_art {
        return Some((name, blur));
    }
    installed_art(db, s.room.pick.as_ref()?)
}

fn chart(s: &Session, db: &Data, scores: bool, interactive: bool) -> Option<Do> {
    let art = cover_panel();
    let band = art.row(art.y - 53., 51.);
    band.fill(a(BLACK, 0.71));
    band.col(0., 5.).fill(CYAN_LIGHT);
    let title = if scores {
        "多人结算"
    } else {
        mode_name(s.room.mode)
    };
    label(title, band.x + 21., band.cy(), 23., WHITE);
    let who = if s.picker() {
        "我"
    } else {
        s.room.name(s.room.picker)
    };
    let extra = if scores && s.room.mode == Mode::Rotate {
        "下轮选曲"
    } else {
        "选曲人"
    };
    trimmed(
        &format!("{extra}   {who}"),
        band.x + 191.,
        band.cy(),
        20.,
        330.,
        a(WHITE, 0.84),
    );
    let rtt = if s.retry {
        "重连中".into()
    } else {
        format!("{} ms", s.rtt)
    };
    right(
        &rtt,
        band.x + band.w - 24.,
        band.cy(),
        19.,
        if s.retry { SUN } else { CYAN_LIGHT },
    );
    let can_open =
        interactive && !s.retry && s.room.phase == Phase::Lobby && s.room.upload.is_none();
    art.shadow(13., 0.39);
    art.fill(BLACK);
    if let Some(p) = &s.room.pick {
        if let Some((name, _)) = cover(s, db) {
            art.cover(name, WHITE);
        } else if let Some(tex) = s.art.tex.as_ref() {
            cover_texture(tex.clone(), art.x, art.y, art.w, art.h, slant(art.h), WHITE);
        }
        let strip = art.row(art.y + art.h - 157., 157.);
        strip.shade(a(BLACK, 0.), a(BLACK, 0.84));
        let bottom = art.row(art.y + art.h - 105., 105.);
        trimmed(
            &chart_label(p),
            bottom.x + 37.,
            bottom.cy() - 16.,
            38.,
            620.,
            WHITE,
        );
        trimmed(
            &p.composer,
            bottom.x + 28.,
            bottom.cy() + 22.,
            21.,
            620.,
            a(WHITE, 0.84),
        );
        INFO.fill(a(BLACK, 0.52));
        let strip = library::DifficultyStrip::new(INFO, 1.);
        strip.rail.fill(WHITE);
        strip.selected(
            0.,
            &level_text(p.level),
            &p.difficulty,
            diff_color(&p.difficulty),
        );
        trimmed(
            &source_line(p),
            INFO.x + strip.rail.w + 26.,
            INFO.cy(),
            21.,
            400.,
            WHITE,
        );
        let tag = if s.media.is_some() {
            "已就绪"
        } else if scores {
            "本局结束"
        } else if can_open {
            if s.picker() { "换曲" } else { "提议" }
        } else {
            ""
        };
        INFO.col(531., 159.).caption(tag, 20., CYAN_LIGHT);
    } else {
        art.cover("AllSong", a(WHITE, 0.36));
        art.shade(a(BLACK, 0.18), a(BLACK, 0.56));
        let point = vec2(art.cx() + 7., art.cy() - 32.);
        for v in [vec2(22., 0.), vec2(0., 22.)] {
            let a = point - v;
            let b = point + v;
            draw_line(a.x, a.y, b.x, b.y, 3.5, WHITE);
        }
        art.row(art.cy() + 13., 51.).caption(
            if s.picker() {
                "选择本局曲目"
            } else {
                "向选曲人提议曲目"
            },
            28.,
            WHITE,
        );
        INFO.fill(a(BLACK, 0.52));
        INFO.caption(
            if s.picker() {
                "服务器曲库    /    Phira    /    自定义"
            } else {
                "服务器曲库    /    Phira"
            },
            23.,
            WHITE,
        );
    }
    let progress = s
        .room
        .upload
        .as_ref()
        .map(|v| v.percent)
        .or_else(|| (s.task == Some(Task::Receive)).then(|| s.progress()));
    if let Some(pct) = progress {
        let rail = art.row(art.y + art.h, 6.);
        rail.fill(a(BLACK, 0.48));
        rail.col(0., rail.w * pct.min(100) as f32 / 100.)
            .fill(CYAN_LIGHT);
    }
    if can_open && (art.clicked() || INFO.clicked()) {
        return Some(Do::Browse);
    }
    if scores && interactive && art.clicked() && !s.ready() && s.prepared.is_none() {
        return Some(Do::Personal);
    }
    None
}

impl App {
    pub(super) fn room_start(&mut self) {
        let s = &self.multi.session;
        let (Some(started), Phase::Playing { start_ms }) = (s.start_cue, s.room.phase) else {
            return;
        };
        // Fit the selector wipe into the remaining network lead time.
        let elapsed = started.elapsed().as_secs_f32();
        let remaining = start_ms.saturating_sub(s.server_ms()) as f32 / 1000.;
        let progress = elapsed / (elapsed + remaining).max(0.001);
        if self.wipe.is_none() && progress < 1. {
            self.room_view(false);
            self.wipe = ui::grab_viewport();
        }
        let s = &self.multi.session;
        let artwork = cover(s, &self.db);
        stage::start_backdrop(artwork.map_or("AllSongBlur", |(_, bg)| bg), 0.);
        if let Some((art, _)) = artwork {
            library::draw_art(cover_panel(), art, s.mirror);
        } else if let Some(tex) = &s.art.tex {
            let p = cover_panel();
            cover_texture(tex.clone(), p.x, p.y, p.w, p.h, slant(p.h), WHITE);
        }
        if let Some(pick) = &s.room.pick {
            library::draw_selection_label(
                &chart_label(pick),
                &pick.composer,
                &level_text(pick.level),
                &pick.difficulty,
                Vec2::ZERO,
            );
        }
        stage::draw_start_wipe(&mut self.wipe, progress * 0.55);
    }

    pub(super) fn room_view(&mut self, scores: bool) {
        let invite = self.invite_text();
        let s = &mut self.multi.session;
        let starting = s.start_cue.is_some();
        let interactive = s.panel == Panel::None && !starting;
        let mut command = None;
        let bg = cover(s, &self.db).map_or("AllSongBlur", |(_, blur)| blur);
        menu_bg(bg, 0.5, self.page_time, 0.95);
        let bar = TOOLBAR.offset(0., top());
        bar.fill(a(BLACK, 0.66));
        if scores {
            sort_bar(
                bar,
                &mut s.score_order,
                &mut s.score_reverse,
                &["名次", "准确率", "连击", "昵称"],
                interactive,
            );
        } else {
            sort_bar(
                bar,
                &mut s.member_order,
                &mut s.member_reverse,
                &["加入顺序", "昵称", "状态"],
                interactive,
            );
        }
        let idle = s.room.phase == Phase::Lobby && !s.retry;
        let can_pick = idle && s.room.upload.is_none();
        let has_detail = scores
            && self.stage.online
            && !self.stage.results.is_empty()
            && s.played == s.room.round;
        let main = bar.col(184., 175.);
        let enabled = if scores {
            has_detail && !s.ready() && s.prepared.is_none()
        } else {
            can_pick
        };
        let text = if scores {
            "个人详情"
        } else if !s.picker() {
            "提议曲目"
        } else if s.room.pick.is_some() {
            "更换曲目"
        } else {
            "选择曲目"
        };
        if choice(main, text, false, interactive && enabled) {
            command = Some(if scores { Do::Personal } else { Do::Browse });
        }
        let more = bar.col(360., 150.);
        if choice(more, "房间设置", false, interactive) {
            command = Some(Do::Open(Panel::Control));
        }
        let chat = bar.col(511., 154.);
        let unread = s.chat.unread;
        let caption = if unread > 0 {
            format!("消息   {}", unread.min(99))
        } else {
            "房间消息".into()
        };
        if choice(chat, &caption, false, interactive) || interactive && key(KeyCode::T) {
            command = Some(Do::Open(Panel::Chat));
        }
        if unread > 0 {
            chat.row(chat.y + chat.h - 4., 4.).fill(CYAN_LIGHT);
        }
        let code = Plate::top(947., top() + 8.33, 554., 93.33);
        code.fill(a(BLACK, 0.66));
        let value = if s.hide_code {
            "••••••".into()
        } else {
            code_text(&s.room.code, if s.room.code.len() > 8 { 4 } else { 3 })
        };
        label("房间码", code.x + 33., code.cy(), 22., a(WHITE, 0.79));
        middle(&value, code.x + 268., code.cy(), 30., 288., WHITE);
        let copy = code.col(413., 141.);
        copy.fill(a(
            WHITE,
            if copy.hover() && interactive {
                0.24
            } else {
                0.1
            },
        ));
        copy.caption("复制", 22., WHITE);
        if interactive && copy.clicked() {
            command = Some(Do::Copy(s.room.code.clone()));
        }
        if interactive && code.col(0., 413.).clicked() {
            s.hide_code = !s.hide_code;
        }
        if let Some(picked) = members(s, &self.db, scores, interactive) {
            command = Some(match picked {
                Do::Copy(_) => Do::Copy(invite),
                other => other,
            });
        }
        if let Some(open) = chart(s, &self.db, scores, interactive) {
            command = Some(open);
        }
        let p = INFO.row(INFO.y + 94., 53.);
        let tip = status_line(s, scores);
        let busy = s.retry
            || s.task.is_some()
            || s.room.upload.is_some()
            || matches!(s.room.phase, Phase::Playing { .. }) && s.room.round > s.played && !starting;
        if busy {
            animation::loading(p.x + 52., p.cy(), 0.86, WHITE, self.page_time);
        }
        let pad = if busy { 96. } else { 12. };
        trimmed(
            &tip,
            p.x + pad,
            p.cy(),
            22.,
            476. - pad,
            if s.problem.is_some() { SUN } else { WHITE },
        );
        let sub = p.col(488., 194.);
        if scores {
            if choice(
                sub,
                "回到房间",
                false,
                interactive && s.room.phase == Phase::Results && !s.retry,
            ) {
                command = Some(Do::Send(Action::Back));
            }
        } else if s.room.proposal.is_some() && s.picker() {
            if choice(sub, "查看提议", true, interactive && idle) {
                command = Some(Do::Open(Panel::Suggestion));
            }
        } else if !s.host() && !s.rest() {
            if choice(sub, "本局休息", false, interactive && idle) {
                command = Some(Do::Rest);
            }
        } else if s.room.mode == Mode::Rotate && (s.picker() || s.host()) {
            if choice(
                sub,
                "跳过本轮选曲",
                false,
                interactive && idle && s.room.members.len() > 1,
            ) {
                command = Some(Do::Send(Action::Pass));
            }
        } else if s.host() && s.ready() && s.room.ready() {
            if choice(sub, "取消准备", false, interactive && idle) {
                command = Some(Do::CancelReady);
            }
        }
        let (caption, click) = primary(s, scores);
        if starting {
            action("开始", false, true);
            return;
        }
        if action(caption, interactive, click.is_some()) {
            command = click;
        }
        if back() && interactive {
            command = Some(if scores && s.room.phase == Phase::Results {
                Do::Send(Action::Back)
            } else {
                Do::Open(Panel::Leave)
            });
        }
        if !interactive {
            self.online_panels();
        } else if let Some(c) = command {
            self.run_do(c);
        }
    }
}
