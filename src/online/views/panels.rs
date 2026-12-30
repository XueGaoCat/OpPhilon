use super::*;

fn frame(title: &str, height: f32) -> Plate {
    let p = Plate::new(400., 450. - height / 2., 800., height);
    p.shadow(24., 0.57);
    p.fill(Color::new(0.065, 0.075, 0.09, 0.985));
    let bar = p.row(p.y, 76.);
    bar.fill(a(WHITE, 0.085));
    bar.col(0., 6.).fill(CYAN_LIGHT);
    trimmed(title, bar.x + 38., bar.cy(), 31., 690., WHITE);
    p
}

const DANGER: Color = Color::new(1., 0.32, 0.35, 1.);

fn warning_frame(title: &str, height: f32) -> Plate {
    let p = Plate::new(400., 450. - height / 2., 800., height);
    p.shadow(24., 0.57);
    p.fill(Color::new(0.10, 0.045, 0.052, 0.985));
    let bar = p.row(p.y, 76.);
    bar.fill(a(DANGER, 0.20));
    bar.col(0., 6.).fill(DANGER);
    trimmed(title, bar.x + 38., bar.cy(), 31., 690., WHITE);
    p
}

fn risk_dialogue(title: &str, body: &[String]) -> Option<bool> {
    let p = warning_frame(title, 292. + body.len() as f32 * 47.);
    for (i, row) in body.iter().enumerate() {
        let r = p.row(p.y + 112. + 47. * i as f32, 46.);
        trimmed(
            row,
            r.x + 43.,
            r.cy(),
            if i == 0 { 26. } else { 22. },
            r.w - 90.,
            if i == 0 {
                WHITE
            } else {
                Color::new(1., 0.68, 0.70, 1.)
            },
        );
    }
    let foot = p.row(p.y + p.h - 90., 90.);
    let accept = foot.col(0., foot.w * 0.5);
    let cancel = foot.col(foot.w * 0.5, foot.w * 0.5);
    let hot = accept.hover();
    accept.fill(if hot {
        DANGER
    } else {
        a(DANGER, 0.80)
    });
    accept.caption("接受风险", 24., WHITE);
    if accept.clicked() {
        return Some(true);
    }
    if choice(cancel, "取消", false, true)
        || escape()
        || key(KeyCode::Enter)
        || key(KeyCode::KpEnter)
        || pressed() && !p.contains(pointer_start())
    {
        return Some(false);
    }
    None
}

fn dialogue(
    title: &str,
    body: &[String],
    cancel: &str,
    confirm: &str,
    enabled: bool,
) -> Option<bool> {
    let p = frame(title, 292. + body.len() as f32 * 47.);
    for (i, row) in body.iter().enumerate() {
        let r = p.row(p.y + 112. + 47. * i as f32, 46.);
        trimmed(
            row,
            r.x + 43.,
            r.cy(),
            if i == 0 { 26. } else { 22. },
            r.w - 90.,
            if i == 0 { WHITE } else { a(WHITE, 0.79) },
        );
    }
    let foot = p.row(p.y + p.h - 90., 90.);
    let left = foot.col(0., foot.w * 0.5);
    let right = foot.col(foot.w * 0.5, foot.w * 0.5);
    if choice(left, cancel, false, true) || escape() || pressed() && !p.contains(pointer_start()) {
        return Some(false);
    }
    if choice(right, confirm, true, enabled)
        || enabled && (key(KeyCode::Enter) || key(KeyCode::KpEnter))
    {
        return Some(true);
    }
    None
}

fn setting(p: Plate, text: &str, value: &str, active: bool) -> bool {
    let hot = active && p.hover();
    if hot {
        p.fill(a(WHITE, 0.12));
    }
    p.row(p.y + p.h - 1., 1.).fill(a(WHITE, 0.16));
    trimmed(text, p.x + 39., p.cy(), 23., 432., WHITE);
    right(
        value,
        p.x + p.w - 41.,
        p.cy(),
        23.,
        if active { CYAN_LIGHT } else { a(WHITE, 0.65) },
    );
    active && p.clicked()
}

impl App {
    fn room_settings(&mut self) -> Option<Do> {
        let s = &mut self.multi.session;
        let p = frame("房间设置", 606.);
        let row = |i: usize| p.row(p.y + 84. + 72. * i as f32, 72.);
        let change = s.host() && s.room.phase == Phase::Lobby && !s.retry;
        let mut command = None;
        if setting(row(0), "选曲方式", mode_name(s.room.mode), change) {
            command = Some(Do::Send(Action::Mode(if s.room.mode == Mode::Rotate {
                Mode::Host
            } else {
                Mode::Rotate
            })));
        }
        let toggle = |on| if on { "已开启" } else { "已关闭" };
        if setting(
            row(1),
            "自动接收服务器和中转谱面",
            toggle(s.automatic),
            true,
        ) {
            s.automatic = !s.automatic;
            if s.automatic
                && !s.rest()
                && s.room.phase == Phase::Lobby
                && s.task.is_none()
                && s.media.is_none()
                && s.room.pick.as_ref().is_some_and(|p| p.bytes > 0)
            {
                command = Some(Do::Download);
            }
        }
        if setting(row(2), "隐藏房间码", toggle(s.hide_code), true) {
            s.hide_code = !s.hide_code;
        }
        let hud = match self.multi.hud_mode {
            0 => "排名与分差",
            1 => "只显示排名",
            _ => "隐藏",
        };
        if setting(row(3), "游玩中显示", hud, true) {
            self.multi.hud_mode = (self.multi.hud_mode + 1) % 3;
        }
        if setting(
            row(4),
            "房间内镜像",
            toggle(s.mirror),
            s.room.phase == Phase::Lobby && !s.ready() && s.prepared.is_none() && s.task.is_none(),
        ) {
            s.mirror = !s.mirror;
        }
        let hint = if s.host() {
            "点击其他成员可转交房主"
        } else {
            "选曲方式由房主设置"
        };
        row(5).caption(hint, 20., a(WHITE, 0.7));
        if choice(p.row(p.y + p.h - 85., 85.), "返回", true, true)
            || escape()
            || pressed() && !p.contains(pointer_start())
        {
            return Some(Do::Open(Panel::None));
        }
        command
    }

    pub(super) fn panel_content(&mut self) -> Option<Do> {
        let s = &mut self.multi.session;
        match s.panel {
            Panel::Chat => self.chat_panel(),
            Panel::Control => self.room_settings(),
            Panel::Leave => {
                let handoff = s
                    .host()
                    .then(|| {
                        s.room
                            .members
                            .iter()
                            .find(|m| m.id != s.me && m.available())
                    })
                    .flatten();
                let text = if let Some(m) = handoff {
                    format!("房主将转交给 {}", m.name)
                } else if s.room.members.len() == 1 {
                    "离开后房间将解散".into()
                } else {
                    "其他玩家可以继续游玩".into()
                };
                let hint = if s.room.upload.as_ref().is_some_and(|v| v.by == s.me) {
                    "正在上传的文件将被取消"
                } else {
                    "本局接收的临时谱面和音频将清除"
                };
                let ok = dialogue("离开房间", &[text, hint.into()], "留在房间", "离开", true)?;
                let next = handoff.map(|m| m.id);
                Some(if ok {
                    next.map_or(Do::Leave, Do::TransferLeave)
                } else {
                    Do::Open(Panel::None)
                })
            }
            #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
            Panel::EndServer => {
                let ok = dialogue(
                    "关闭局域网服务",
                    &[
                        "所有连接本机的房间都将断开".into(),
                        "关闭后可随时重新启动".into(),
                    ],
                    "取消",
                    "关闭服务",
                    true,
                )?;
                Some(if ok {
                    Do::StopHost
                } else {
                    Do::Open(Panel::None)
                })
            }
            Panel::Share => {
                let Some(offer) = s.offer.as_ref() else {
                    return Some(Do::Open(Panel::None));
                };
                let p = &offer.pick;
                let lines = [
                    chart_label(p),
                    format!(
                        "{}   {}   /   {}",
                        p.difficulty,
                        level_text(p.level),
                        megabytes(p.bytes)
                    ),
                    "音频、谱面和曲绘将经服务器发给房内成员".into(),
                    "请确认你有权分享这些文件".into(),
                ];
                let ok = dialogue(
                    "分享自定义谱面",
                    &lines,
                    "取消",
                    "上传并选定",
                    s.picker() && !s.retry && s.room.phase == Phase::Lobby,
                )?;
                Some(if ok { Do::Upload } else { Do::DiscardOffer })
            }
            Panel::Member(id) => {
                let Some(m) = s.room.member(id) else {
                    return Some(Do::Open(Panel::None));
                };
                let mine = m.id == s.me;
                let can_transfer =
                    s.host() && !mine && m.available() && s.room.phase == Phase::Lobby && !s.retry;
                let can_pass = mine
                    && s.picker()
                    && s.room.mode == Mode::Rotate
                    && s.room.phase == Phase::Lobby
                    && s.room.members.len() > 1;
                let can_show = mine
                    && s.screen == Screen::Scores
                    && self.stage.online
                    && !self.stage.results.is_empty()
                    && !s.ready()
                    && s.prepared.is_none();
                let mut lines = vec![
                    format!("{}    /    {}", m.name, super::lobby::role(&s.room, m)),
                    super::lobby::state(m, s, s.screen == Screen::Scores).0,
                ];
                if s.screen == Screen::Scores && m.playing {
                    lines.push(format!(
                        "准确率  {:.2}%     最高连击  {}",
                        m.score.accuracy() * 100.,
                        m.score.max_combo
                    ));
                    lines.push(format!(
                        "Perfect {}    Good {}    Bad {}    Miss {}",
                        m.score.perfect, m.score.good, m.score.bad, m.score.miss
                    ));
                }
                let (title, act) = if can_transfer {
                    ("转交房主", Some(Do::Send(Action::Transfer(id))))
                } else if can_pass {
                    ("跳过选曲", Some(Do::Send(Action::Pass)))
                } else if can_show {
                    ("个人详情", Some(Do::Personal))
                } else {
                    ("确定", None)
                };
                let ok = dialogue("成员信息", &lines, "返回", title, true)?;
                Some(if ok {
                    act.unwrap_or(Do::Open(Panel::None))
                } else {
                    Do::Open(Panel::None)
                })
            }
            Panel::Suggestion => {
                let Some((by, pick)) = &s.room.proposal else {
                    return Some(Do::Open(Panel::None));
                };
                let lines = [
                    chart_label(pick),
                    format!(
                        "{}   {}     /     {}",
                        pick.difficulty,
                        level_text(pick.level),
                        source_line(pick)
                    ),
                    format!("由 {} 提议", s.room.name(*by)),
                ];
                let ok = dialogue(
                    "曲目提议",
                    &lines,
                    "忽略",
                    "选用",
                    s.picker() && !s.retry && s.room.phase == Phase::Lobby,
                )?;
                Some(Do::Send(if ok {
                    Action::Choose(pick.clone())
                } else {
                    Action::Decline
                }))
            }
            Panel::InsecureHttp => {
                let ok = risk_dialogue(
                    "安全警告",
                    &[
                        "当前服务器使用 HTTP，推荐使用 HTTPS。".into(),
                        "HTTP 服务器不安全，仅会用于开发用途，是否继续？".into(),
                    ],
                )?;
                Some(if ok {
                    Do::ConnectInsecure
                } else {
                    Do::Open(Panel::None)
                })
            }
            Panel::None => None,
        }
    }
}
