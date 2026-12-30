use super::*;

fn mode_list(create: bool, interactive: bool) -> Option<bool> {
    let lane = Plate::top(225., 0., 563., H);
    let top_y = top() + 105.;
    lane.row(top_y, bottom() - top_y).fill(a(BLACK, 0.29));
    let mut selected = None;
    let heading = lane.row(173., 54.);
    trimmed(
        "选择房间操作",
        heading.x + 25.,
        heading.cy(),
        25.,
        heading.w - 46.,
        WHITE,
    );
    heading.row(heading.y + heading.h, 1.).fill(a(WHITE, 0.29));
    for (i, title, subtitle) in [
        (0, "创建房间", "自定房间码与选曲方式"),
        (1, "加入房间", "输入好友的房间码"),
    ] {
        let active = create == (i == 0);
        let y = library::ACTIVE_Y + i as f32 * 129.;
        let p = lane.row(y - 60., 120.);
        if active {
            p.fill(a(BLACK, 0.57));
            let chip = p.col(p.w - 124.6, 124.6).row(y - 65.83, 131.66);
            chip.shadow(15., 0.42);
            chip.fill(WHITE);
            if i == 0 {
                draw_line(chip.cx() - 19., y, chip.cx() + 19., y, 4., INK);
                draw_line(chip.cx(), y - 19., chip.cx(), y + 19., 4., INK);
            } else {
                let (x, y) = (chip.cx(), chip.cy());
                draw_line(x - 21., y, x + 20., y, 3., INK);
                for dy in [-16., 16.] {
                    draw_line(x + 20., y, x + 4., y + dy, 3., INK);
                }
            }
        } else if interactive && p.hover() {
            p.fill(a(WHITE, 0.12));
        }
        label(
            title,
            p.x + 28.,
            y - 15.,
            if active { 46. } else { 33. },
            WHITE,
        );
        label(
            subtitle,
            p.x + 20.,
            y + 30.,
            21.,
            a(WHITE, if active { 0.94 } else { 0.71 }),
        );
        if interactive && p.clicked() {
            selected = Some(i == 0);
        }
    }
    if interactive {
        if key(KeyCode::Up) {
            selected = Some(true);
        }
        if key(KeyCode::Down) {
            selected = Some(false);
        }
        if key(KeyCode::Tab) {
            selected = Some(!create);
        }
    }
    selected
}

fn pairing(s: &Session, art: Plate, interactive: bool, time: f32) -> Option<Do> {
    let Some((code, confirmation, since, contact)) = &s.pairing else {
        animation::loading(art.cx(), art.cy() - 21., 1.52, WHITE, time);
        art.row(art.cy() + 22., 50.)
            .caption("正在连接服务器", 24., WHITE);
        return None;
    };
    let second = confirmation.is_some();
    let remaining = 180u64.saturating_sub(since.elapsed().as_secs());
    let step = if second {
        "02   /   确认登录"
    } else {
        "01   /   QQ 配对"
    };
    let command = match confirmation {
        None => pair_code(code),
        Some(pin) => pin.clone(),
    };
    let y = if contact.is_some() {
        art.y + 20.
    } else {
        art.y + 48.
    };
    let row = art.row(y, 47.);
    label(step, row.x + 40., row.cy(), 30., WHITE);
    right(
        &format!("{}:{:02}", remaining / 60, remaining % 60),
        row.x + row.w - 45.,
        row.cy(),
        24.,
        CYAN_LIGHT,
    );
    let cmd = art.row(y + 67., 84.).col(35., art.w - 70.);
    cmd.fill(WHITE);
    cmd.caption(&command, 36., INK);
    let instructions = if second {
        [
            "用刚才的 QQ，在同一会话 @机器人 发送上方四位数字",
            "请只确认自己设备上发起的登录",
        ]
    } else {
        [
            "在 QQ 群 @机器人（或私聊）发送上方验证码",
            "再回到这里查看四位确认数字",
        ]
    };
    for (i, text) in instructions.iter().enumerate() {
        art.row(y + 164. + 37. * i as f32, 38.)
            .caption(text, 22., a(WHITE, 0.88));
    }
    let mut copy = art.row(y + 278., 52.).col(160., art.w - 320.);
    if let Some(info) = contact {
        let details = art.row(y + 250., 46.).col(35., art.w - 70.);
        if !info.bot_name.is_empty() {
            details.caption(&format!("群内机器人   {}", info.bot_name), 23., CYAN_LIGHT);
        }
        let buttons = art.row(y + 309., 60.).col(35., art.w - 70.);
        let has_number = !info.group_number.is_empty();
        let has_link = !info.group_link.is_empty();
        let width = if has_number {
            buttons.w - 180. - if has_link { 152. } else { 0. }
        } else {
            0.
        };
        if has_number {
            let number = buttons.col(0., width - 3.);
            if choice(
                number,
                &format!("QQ群  {}", info.group_number),
                false,
                interactive,
            ) {
                return Some(Do::Copy(info.group_number.clone()));
            }
        }
        if has_link {
            let link = buttons.col(width, if has_number { 149. } else { buttons.w - 183. });
            if choice(link, "加入QQ群", true, interactive) {
                return Some(Do::OpenQqGroup(info.group_link.clone()));
            }
        }
        copy = if has_link || has_number {
            buttons.col(buttons.w - 180., 180.)
        } else {
            buttons.col(120., buttons.w - 240.)
        };
    }
    if choice(copy, "复制验证码", false, interactive) || interactive && cmd.clicked() {
        return Some(Do::Copy(command));
    }
    None
}

impl App {
    pub(super) fn online_home(&mut self, connected: bool) {
        let modal = self.multi.session.panel != Panel::None;
        let editing = self.multi.code.editing() || self.multi.address.editing();
        let interactive = !connected && !editing && !modal;
        menu_bg("AllSongBlur", 0.46, self.page_time, 0.97);
        let bar = TOOLBAR.offset(0., top());
        bar.fill(a(BLACK, 0.66));
        bar.col(0., 235.).caption("多人联机", 34., WHITE);
        bar.col(235., 1.).row(bar.y + 22., 49.).fill(a(WHITE, 0.38));
        let mut command = None;
        let profile = self.profile();
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        let hosting = false;
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        let hosting = self.multi.host.is_some();
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        {
            let btn = bar.col(236., 429.);
            let starting = self.multi.hosting.is_some();
            let text = if starting {
                "正在启动"
            } else if hosting {
                "关闭本机服务"
            } else {
                "启动局域网服务"
            };
            if starting {
                animation::loading(btn.cx() - 104., btn.cy(), 0.9, WHITE, self.page_time);
            }
            if interactive && btn.hover() {
                btn.fill(a(WHITE, 0.09));
            }
            btn.caption(text, 24., if hosting { CYAN_LIGHT } else { WHITE });
            if interactive && !starting && btn.clicked() {
                command = Some(if hosting {
                    Do::Open(Panel::EndServer)
                } else {
                    Do::StartHost
                });
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        bar.col(236., 429.)
            .caption("好友对战   /   2 – 4 人", 23., WHITE);
        if let Some(create) = mode_list(self.multi.create, interactive)
            && create != self.multi.create
        {
            self.multi.create = create;
            self.sound("Tap1");
        }
        let lane = Plate::top(225., 0., 563., H);
        if hosting {
            let address = lane.row(627., 91.);
            address.fill(a(BLACK, 0.46));
            address.col(0., 4.).fill(CYAN_LIGHT);
            label(
                "局域网地址",
                address.x + 32.,
                address.cy() - 18.,
                18.,
                CYAN_LIGHT,
            );
            trimmed(
                &self.multi.local_addr,
                address.x + 22.,
                address.cy() + 15.,
                26.,
                386.,
                WHITE,
            );
            address.col(430., 119.).caption("复制", 22., WHITE);
            if interactive && address.clicked() && !self.multi.local_addr.is_empty() {
                command = Some(Do::Copy(self.multi.local_addr.clone()));
            }
        }
        let art = cover_panel();
        let band = art.row(art.y - 53., 51.);
        band.fill(a(BLACK, 0.72));
        band.col(0., 5.).fill(CYAN_LIGHT);
        label(
            if connected {
                "连接房间"
            } else if self.multi.create {
                "创建房间"
            } else {
                "加入房间"
            },
            band.x + 23.,
            band.cy(),
            23.,
            WHITE,
        );
        let account = self.multi.account.as_ref().filter(|(url, _, _)| {
            Endpoint::parse(&self.multi.address.text).is_ok_and(|ep| ep.http == *url)
        });
        let status =
            account.map_or_else(|| "2 – 4 人".into(), |(_, uid, _)| format!("UID   {uid}"));
        right(
            &status,
            band.x + band.w - 27.,
            band.cy(),
            20.,
            a(WHITE, 0.8),
        );
        art.shadow(13., 0.34);
        art.fill(a(BLACK, 0.61));
        let back_hit = back();
        if connected {
            command = pairing(&self.multi.session, art, !modal, self.page_time).or(command);
            if action("取消连接", !modal, true) || back_hit && !modal {
                command = Some(Do::CancelConnect);
            }
        } else {
            let server = art.row(art.y + 89., 68.).col(40., art.w - 80.);
            let code = art.row(art.y + 248., 68.).col(40., art.w - 80.);
            label("服务器地址", server.x + 13., server.y - 27., 26., WHITE);
            let preset = art.row(server.y - 52., 46.).col(art.w - 320., 280.);
            if choice(
                preset,
                "一键填入内测服务器",
                self.multi.address.text == BETA_SERVER,
                interactive,
            ) {
                self.multi.address.clear();
                self.multi.address.text = BETA_SERVER.into();
                self.sound("Tap1");
            }
            label("房间码", code.x + 13., code.y - 27., 26., WHITE);
            let hint = if self.multi.create {
                "留空自动生成"
            } else {
                "输入收到的房间码"
            };
            let mut handled = editing;
            if modal {
                server.caption(&self.multi.address.text, 24., WHITE);
                code.caption(&self.multi.code.text, 24., WHITE);
            } else {
                handled |= self.multi.address.field(
                    server,
                    "局域网地址或服务器域名",
                    "输入联机服务器地址",
                    false,
                );
                handled |= self.multi.code.field(code, hint, "输入房间码", false);
            }
            let hint = art.row(art.y + 332., 44.);
            label(
                "支持 4–12 位字母、数字、短横线和下划线",
                hint.x + 43.,
                hint.cy(),
                19.,
                a(WHITE, 0.69),
            );
            if self.multi.create {
                INFO.fill(a(BLACK, 0.34));
                let host = INFO.col(0., INFO.w / 2.);
                let rotate = INFO.col(INFO.w / 2., INFO.w / 2.);
                for (p, mode) in [(host, Mode::Host), (rotate, Mode::Rotate)] {
                    if choice(
                        p,
                        mode_name(mode),
                        self.multi.mode == mode,
                        !modal && !handled,
                    ) {
                        self.multi.mode = mode;
                        self.sound("Tap1");
                    }
                }
                let note = if self.multi.mode == Mode::Host {
                    "房主选择曲目，其他玩家可提议"
                } else {
                    "每局结束后，按加入顺序轮流选曲"
                };
                label(note, INFO.x - 11., INFO.y + 110., 21., a(WHITE, 0.87));
            } else {
                INFO.fill(a(BLACK, 0.48));
                INFO.caption("请输入与房主相同的服务器地址", 23., WHITE);
            }
            let allowed = !self.multi.address.text.trim().is_empty()
                && (self.multi.create || !self.multi.code.text.trim().is_empty());
            if action(
                if self.multi.create {
                    "创建房间"
                } else {
                    "加入房间"
                },
                !modal && !handled,
                allowed,
            ) {
                command = Some(Do::Connect);
            }
            if !modal && !handled {
                if profile {
                    self.open_settings(1);
                    return;
                }
                if back_hit {
                    command = Some(Do::Back);
                }
            }
        }
        if modal {
            self.online_panels();
        } else if let Some(command) = command {
            self.run_do(command);
        }
    }
}
