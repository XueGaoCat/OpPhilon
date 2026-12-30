use super::views::{action, installed_art, sort_bar, source_line};
use super::*;
use library::{ACTIVE_Y, INFO, TOOLBAR, cover_panel};
use motion::{Axis, LIST_STEP};

// Group by the immutable in-pack song id, never by title: different songs
// and standalone custom packs may have identical display names.
#[derive(Default)]
pub(super) struct SongGroup {
    bases: Vec<usize>,
    branches: Vec<usize>,
    search: String,
    sort_title: String,
}
fn chart_key(p: &Pick) -> &str {
    match &p.source {
        Source::Pack { chart, .. } => chart,
        _ => &p.difficulty,
    }
}
impl SongGroup {
    fn preferred(&self, catalog: &[Pick], key: &str) -> usize {
        self.bases
            .iter()
            .position(|&i| chart_key(&catalog[i]) == key)
            .or_else(|| {
                self.bases
                    .iter()
                    .position(|&i| chart_key(&catalog[i]) == "IN")
            })
            .unwrap_or(0)
    }
    fn chart(&self, catalog: &[Pick], key: &str, branch: Option<u8>) -> usize {
        let base = self.bases[self.preferred(catalog, key)];
        if let Some(letter) = branch {
            let difficulty = chart_key(&catalog[base]);
            if let Some(&i) = self.branches.iter().find(|&&i| {
                matches!(&catalog[i].source,
                Source::Pack{chart,branch:Some(n),..} if *n==letter&&chart==difficulty)
            }) {
                return i;
            }
        }
        base
    }
}
fn group_catalog(catalog: &[Pick]) -> Vec<SongGroup> {
    let mut groups = Vec::<SongGroup>::new();
    let mut indices = HashMap::new();
    for (i, pick) in catalog.iter().enumerate() {
        let mut add = || {
            let idx = groups.len();
            groups.push(SongGroup {
                sort_title: pick.title.to_lowercase(),
                search: format!("{} {}", pick.title, pick.composer).to_lowercase(),
                ..Default::default()
            });
            idx
        };
        let row = match &pick.source {
            Source::Pack { song, .. } => *indices.entry(song.as_str()).or_insert_with(add),
            _ => add(),
        };
        let group = &mut groups[row];
        if matches!(
            pick.source,
            Source::Pack {
                branch: Some(_),
                ..
            }
        ) {
            group.branches.push(i);
        } else {
            group.bases.push(i);
            group
                .search
                .push_str(&format!(" {} {}", pick.difficulty, chart_key(pick)).to_lowercase());
        }
    }
    groups.retain(|g| !g.bases.is_empty());
    for g in &mut groups {
        g.bases.sort_by_key(|&i| match chart_key(&catalog[i]) {
            "EZ" => 0,
            "HD" => 1,
            "IN" => 2,
            "AT" => 3,
            "Legacy" => 4,
            "LY" => 5,
            _ => 6,
        });
    }
    groups
}
impl Browser {
    fn refresh(&mut self, catalog: &[Pick]) {
        if self.groups.is_empty() {
            self.groups = group_catalog(catalog);
            self.dirty = true;
        }
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let query = self.search.text.trim().to_lowercase();
        self.visible = self
            .groups
            .iter()
            .enumerate()
            .filter(|(_, g)| query.is_empty() || g.search.contains(&query))
            .map(|(i, _)| i)
            .collect();
        match self.order {
            1 => self
                .visible
                .sort_by(|&a, &b| self.groups[a].sort_title.cmp(&self.groups[b].sort_title)),
            2 => {
                let level =
                    |i: usize| catalog[self.groups[i].chart(catalog, &self.difficulty, None)].level;
                self.visible.sort_by(|&a, &b| level(a).total_cmp(&level(b)));
            }
            _ => {}
        }
        if self.reverse {
            self.visible.reverse();
        }
        self.index = self
            .visible
            .iter()
            .position(|&i| Some(i) == self.focus)
            .unwrap_or(0);
        self.scroll.teleport(self.index as f32 * LIST_STEP);
        self.axis = None;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Server,
    Phira,
    Custom,
    Local,
}
fn tabs(target: Tab, enabled: bool, can_pick: bool) -> Option<Tab> {
    let bar = TOOLBAR.offset(0., top());
    let mut clicked = None;
    for (tab, label, x, w) in [
        (Tab::Server, "服务器曲库", 181., 183.),
        (Tab::Phira, "Phira", 366., 145.),
        (Tab::Custom, "自定义", 513., 152.),
    ] {
        let p = bar.col(x, w);
        let active = tab == target || target == Tab::Local && tab == Tab::Server;
        let enabled = enabled && (can_pick || tab != Tab::Custom);
        if active {
            p.fill(WHITE);
            p.row(p.y + p.h - 5., 5.).fill(CYAN_LIGHT);
        } else if enabled && p.hover() {
            p.fill(a(WHITE, 0.15));
        }
        p.caption(
            label,
            25.,
            if active {
                INK
            } else {
                a(WHITE, if enabled { 1. } else { 0.42 })
            },
        );
        if enabled && p.clicked() {
            clicked = Some(tab);
        }
    }
    clicked
}
fn current(app: &App) -> Tab {
    if app.lib.chapter == app.db.phira() {
        Tab::Phira
    } else if app.lib.chapter == app.db.custom() {
        Tab::Custom
    } else {
        Tab::Local
    }
}
impl App {
    pub(in crate::app) fn back_to_room(&mut self) {
        self.multi.session.screen = Screen::Room;
        self.multi.session.panel = Panel::None;
        self.lib.settle(&self.db);
        self.go(Online);
    }
    pub(super) fn browse_room(&mut self) {
        if self.multi.session.task.is_some() || self.multi.session.prepared.is_some() {
            self.cancel_ready();
        }
        self.switch_room_tab(Tab::Server);
    }
    fn switch_room_tab(&mut self, tab: Tab) {
        self.sound("Tap1");
        if tab == Tab::Server {
            self.multi.session.screen = Screen::Server;
            self.go(Online);
            return;
        }
        let ch = match tab {
            Tab::Custom => self.db.custom(),
            Tab::Phira => self.db.phira(),
            _ => 0,
        };
        if tab == Tab::Local && self.db.chapters[0].members.is_empty() {
            self.notice("本机还没有安装章节包");
            return;
        }
        if self.lib.chapter != ch {
            let mut next = self
                .multi
                .session
                .per_tab
                .remove(&ch)
                .unwrap_or_else(|| Library::new(&self.db, &self.cfg));
            next.chapter = ch;
            next.auto = false;
            let old = std::mem::replace(&mut self.lib, next);
            self.multi.session.per_tab.insert(old.chapter, old);
        }
        if tab == Tab::Phira
            && (self.db.chapters[ch].members.is_empty()
                || self.scene == Songs && self.lib.list.is_empty())
        {
            self.open_phira();
            return;
        }
        if tab == Tab::Custom && self.db.chapters[ch].members.is_empty() {
            self.pick_charts();
            return;
        }
        self.lib.sort(&self.db, &self.cfg);
        self.go(Songs);
    }
    pub(in crate::app) fn room_picker_toolbar(&mut self, interactive: bool) -> bool {
        let tab = current(self);
        let s = &self.multi.session;
        let bar = TOOLBAR.offset(0., top());
        bar.fill(a(BLACK, 0.66));
        let old = (self.lib.order, self.lib.reverse);
        sort_bar(
            bar,
            &mut self.lib.order,
            &mut self.lib.reverse,
            &["默认", "曲名", "难度", "成绩"],
            interactive,
        );
        if old != (self.lib.order, self.lib.reverse) {
            self.lib.sort(&self.db, &self.cfg);
            self.sound("Tap1");
        }
        let other = tabs(tab, interactive, s.picker());
        let panel = Plate::top(933., top() + 8.33, 560., 93.33);
        panel.fill(a(BLACK, 0.63));
        let random = panel.col(0., 121.);
        icon("Random", random.cx() + 3., random.cy() - 11., 39., WHITE);
        center("随机", random.cx() - 4., random.cy() + 22., 17., WHITE);
        panel
            .col(120., 1.)
            .row(panel.y + 22., 49.)
            .fill(a(WHITE, 0.44));
        let more = panel.col(121., 211.);
        let sub = match tab {
            Tab::Phira => "在线谱面",
            Tab::Custom => "导入谱面",
            _ => "本机同谱",
        };
        more.caption(sub, 23., CYAN_LIGHT);
        panel.col(332., 228.).caption(
            if s.picker() {
                "本轮由我选曲"
            } else {
                "提议曲目"
            },
            21.,
            WHITE,
        );
        if !interactive {
            return true;
        }
        if back() {
            self.back_to_room();
            return true;
        }
        if let Some(to) = other {
            if tab != to {
                self.switch_room_tab(to);
            }
            return true;
        }
        if more.clicked()
            || key(KeyCode::I) && tab == Tab::Custom
            || key(KeyCode::P) && tab == Tab::Phira
        {
            match tab {
                Tab::Phira => self.open_phira(),
                Tab::Custom => self.pick_charts(),
                _ => self.notice("仅适用于所有人已安装的同一张谱，不会上传章节文件"),
            }
            return true;
        }
        if !self.lib.list.is_empty() && self.room_random(random) {
            return true;
        }
        false
    }
    pub(in crate::app) fn room_pick_label(&self) -> &'static str {
        if !self.multi.session.picker() {
            "提议曲目"
        } else if current(self) == Tab::Custom {
            "分享谱面"
        } else {
            "确定曲目"
        }
    }
    pub(in crate::app) fn offer_selection(&mut self, branch: Option<usize>) {
        let s = &self.multi.session;
        if s.room.phase != Phase::Lobby || s.retry || s.room.upload.is_some() {
            self.notice("暂时无法换曲");
            return;
        }
        if !s.picker() && current(self) != Tab::Phira {
            self.notice("还没有轮到你选曲");
            return;
        }
        if self.lib.list.is_empty() {
            return;
        }
        let id = self.lib.song;
        let local = Local {
            song: self.db.songs[id].clone(),
            diff: self.lib.diff,
            branch,
            index: Some(id),
        };
        let Some(cache) = s.cache.clone() else {
            return;
        };
        self.back_to_room();
        self.multi.session.busy(Task::Offer, move |_| {
            cache.offer(local).map(|o| Work::Offer(Box::new(o)))
        });
    }
    pub(super) fn room_catalog(&mut self) {
        let s = &mut self.multi.session;
        let browser = &mut s.browser;
        let art = cover_panel();
        let lane = Plate::top(225., 0., 563., H);
        let bar = TOOLBAR.offset(0., top());
        let time = if self.gallery {
            self.page_time
        } else {
            get_time() as f32
        };
        menu_bg("AllSongBlur", 0.47, time, 0.98);
        let band = art.row(art.y - 53., 51.);
        band.fill(a(BLACK, 0.69));
        band.col(0., 5.).fill(CYAN_LIGHT);
        let before = browser.search.text.clone();
        let typing = browser
            .search
            .show(band.col(297., 401.), "搜索服务器曲库", "搜索服务器曲目");
        let order = (browser.order, browser.reverse);
        bar.fill(a(BLACK, 0.66));
        sort_bar(
            bar,
            &mut browser.order,
            &mut browser.reverse,
            &["默认", "曲名", "难度"],
            !typing,
        );
        let next = tabs(Tab::Server, !typing, s.me == s.room.picker);
        let local = Plate::top(925., top() + 8.33, 252., 93.33);
        local.fill(a(BLACK, 0.61));
        local.caption(
            "本机同谱",
            24.,
            a(WHITE, if s.me == s.room.picker { 1. } else { 0.44 }),
        );
        let count = Plate::top(1180., top() + 8.33, 314., 93.33);
        count.fill(a(BLACK, 0.61));
        count.caption(
            &format!(
                "房间码   {}",
                if s.hide_code {
                    "••••••"
                } else {
                    &s.room.code
                }
            ),
            23.,
            WHITE,
        );
        browser.dirty |= before != browser.search.text || order != (browser.order, browser.reverse);
        browser.refresh(&s.catalog);
        let list = &browser.visible;
        let n = list.len();
        let limit = n.saturating_sub(1) as f32 * LIST_STEP;
        if !typing && n != 0 {
            if pressed() {
                browser.axis = Axis::from_point(pointer_start());
                if browser.axis.is_some() {
                    browser.scroll.start();
                }
            }
            if let Some(axis) = browser.axis {
                browser
                    .scroll
                    .drag(-drag().y * axis.scale(), get_frame_time(), limit);
                if released() || !down() {
                    browser.scroll.release(limit, 0.4, LIST_STEP);
                    browser.axis = None;
                }
            }
            let delta = step();
            if delta != 0 && !key(KeyCode::Left) && !key(KeyCode::Right) {
                browser
                    .scroll
                    .to((browser.scroll.target() + delta as f32 * LIST_STEP).clamp(0., limit));
            }
            if key(KeyCode::Home) {
                browser.scroll.to(0.);
            }
            if key(KeyCode::End) {
                browser.scroll.to(limit);
            }
        }
        browser.scroll.tick(get_frame_time());
        let cursor = browser.scroll.pos / LIST_STEP;
        browser.index = (cursor.round().max(0.) as usize).min(n.saturating_sub(1));
        let selected = list.get(browser.index).copied();
        if browser.focus != selected {
            browser.focus = selected;
            browser.since = get_time();
            browser.art = Art::default();
            browser.branch = None;
            if let Some(idx) = selected {
                browser.badge.teleport(
                    browser.groups[idx].preferred(&s.catalog, &browser.difficulty) as f32,
                );
            }
        }
        let top_y = top() + 105.;
        lane.row(top_y, bottom() - top_y).fill(a(BLACK, 0.29));
        label("服务器曲库", band.x + 21., band.cy(), 22., WHITE);
        right(
            &format!("{} / {n}", if n == 0 { 0 } else { browser.index + 1 }),
            band.x + 276.,
            band.cy(),
            17.,
            a(WHITE, 0.75),
        );
        let mut choose = None;
        for above in [true, false] {
            let (start, end, origin) = if above {
                (top_y, ACTIVE_Y - 60., ACTIVE_Y - 18.33)
            } else {
                (ACTIVE_Y + 60., bottom(), ACTIVE_Y + 18.33)
            };
            clip_rows(start, end, || {
                for (j, &id) in list.iter().enumerate() {
                    let y = origin + (j as f32 - cursor) * LIST_STEP;
                    if y < start - LIST_STEP * 0.5
                        || y > end + LIST_STEP * 0.5
                        || j == browser.index
                    {
                        continue;
                    }
                    let p = lane.row(y - LIST_STEP * 0.5, LIST_STEP);
                    if p.hover() {
                        p.fill(a(WHITE, 0.09));
                    }
                    let item =
                        &s.catalog[browser.groups[id].chart(&s.catalog, &browser.difficulty, None)];
                    let pad = if let Some((image, _)) = installed_art(&self.db, item) {
                        p.col(10., 113.).row(y - 33., 66.).cover(image, WHITE);
                        134.
                    } else {
                        0.
                    };
                    trimmed(
                        &item.title,
                        p.x + 31. + pad,
                        y - 13.,
                        29.,
                        392. - pad,
                        WHITE,
                    );
                    trimmed(
                        &item.composer,
                        p.x + 25. + pad,
                        y + 17.,
                        18.,
                        390. - pad,
                        a(WHITE, 0.68),
                    );
                    middle(
                        &format!("{}  {}", item.difficulty, item.level as u32),
                        p.x + 482.,
                        y,
                        24.,
                        121.,
                        WHITE,
                    );
                    if !typing && activated(|v| (start..end).contains(&v.y) && p.contains(v)) {
                        browser.scroll.to(j as f32 * LIST_STEP);
                    }
                }
            });
        }
        if let Some(i) = selected {
            let group = &browser.groups[i];
            let slots = group.bases.len();
            let strip = library::DifficultyStrip::new(INFO, slots as f32);
            let rail = strip.rail;
            let pos = group.preferred(&s.catalog, &browser.difficulty);
            let mut next_difficulty = None;
            INFO.fill(a(BLACK, 0.53));
            rail.fill(WHITE);
            for (k, &idx) in group.bases.iter().enumerate() {
                let pick = &s.catalog[idx];
                let x = strip.center_x(k as f32);
                if !typing && strip.hit_area(k, slots).clicked() {
                    next_difficulty = Some(k);
                }
                center(
                    &(pick.level as u32).to_string(),
                    x,
                    rail.cy() - 6.3,
                    31.,
                    INK,
                );
                middle(chart_key(pick), x, rail.cy() + 14.5, 15., 69., INK);
            }
            if !typing && slots > 1 {
                if key(KeyCode::Left) {
                    next_difficulty = Some((pos + slots - 1) % slots);
                }
                if key(KeyCode::Right) {
                    next_difficulty = Some((pos + 1) % slots);
                }
            }
            if let Some(idx) = next_difficulty {
                browser.difficulty = chart_key(&s.catalog[group.bases[idx]]).into();
                browser.badge.to(idx as f32);
                browser.dirty = browser.order == 2;
            }
            browser.badge.tick(get_frame_time());
            let base = group.chart(&s.catalog, &browser.difficulty, None);
            let local_art = installed_art(&self.db, &s.catalog[base]);
            art.shadow(13., 0.36);
            art.fill(BLACK);
            if let Some((name, _)) = local_art {
                art.cover(name, WHITE);
            } else {
                if get_time() - browser.since >= 0.16
                    && let Some(access) = &s.access
                {
                    browser.art.request(access, &s.catalog[base], 0);
                }
                if let Some(tex) = browser.art.tex.as_ref() {
                    cover_texture(tex.clone(), art.x, art.y, art.w, art.h, slant(art.h), WHITE);
                }
            }
            if !group.branches.is_empty() {
                let strip = INFO.row(INFO.y + 94., 52.);
                strip.fill(a(BLACK, 0.58));
                let normal = strip.col(0., 130.);
                let branch = browser.branch;
                if branch.is_none() {
                    normal.fill(WHITE);
                }
                normal.caption("常规", 21., if branch.is_none() { INK } else { WHITE });
                if !typing && normal.clicked() {
                    browser.branch = None;
                }
                for (j, letter) in data::RANDOM_LETTERS.iter().enumerate() {
                    let exact = group.chart(&s.catalog, &browser.difficulty, Some(j as u8));
                    let chip = strip.col(130. + j as f32 * 93., 93.);
                    let current = branch == Some(j as u8);
                    if current {
                        chip.fill(WHITE);
                    }
                    chip.caption(
                        letter,
                        24.,
                        if current {
                            INK
                        } else {
                            a(WHITE, if exact == base { 0.3 } else { 1. })
                        },
                    );
                    if !typing && exact != base {
                        if chip.clicked() {
                            browser.branch = Some(j as u8);
                        }
                        if let Some((name, _)) = local_art
                            && activated(|v| {
                                library::letter_at(art, texture(name).size(), v) == Some(j)
                            })
                        {
                            browser.branch = Some(j as u8);
                            choose = Some(s.catalog[exact].clone());
                        }
                    }
                }
            }
            let id = group.chart(&s.catalog, &browser.difficulty, browser.branch);
            if id == base {
                browser.branch = None;
            }
            let p = &s.catalog[id];
            strip.selected(
                browser.badge.pos,
                &(p.level as u32).to_string(),
                chart_key(p),
                diff_color(&p.difficulty),
            );
            trimmed(
                &source_line(p),
                INFO.x + rail.w + 26.,
                INFO.cy(),
                21.,
                INFO.w - rail.w - 54.,
                WHITE,
            );
            library::draw_selection_label(
                &views::chart_label(p),
                &p.composer,
                &(p.level as u32).to_string(),
                &p.difficulty,
                Vec2::ZERO,
            );
            let label = if s.me == s.room.picker {
                "确定曲目"
            } else {
                "提议曲目"
            };
            if action(label, !typing, !s.retry && !browser.scroll.moving()) {
                choose = Some(p.clone());
            }
        } else {
            art.fill(a(BLACK, 0.58));
            art.caption("没有匹配的曲目", 32., WHITE);
        }
        if typing {
            return;
        }
        if back() {
            self.back_to_room();
            return;
        }
        if let Some(tab) = next {
            self.switch_room_tab(tab);
            return;
        }
        if local.clicked() && s.me == s.room.picker {
            self.switch_room_tab(Tab::Local);
            return;
        }
        if let Some(pick) = choose
            && !s.retry
            && s.room.phase == Phase::Lobby
            && s.room.upload.is_none()
        {
            let proposer = !s.picker();
            s.send(if proposer {
                Action::Propose(pick)
            } else {
                Action::Choose(pick)
            });
            self.back_to_room();
            if proposer {
                self.notice("已向选曲人提议");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grouped_search_preserves_same_titles_and_six_random_variants() {
        let pick = |song: &str, chart: &str, branch: Option<u8>| Pick {
            title: "Random".into(),
            composer: "Composer".into(),
            level: if chart == "IN" { 14. } else { 9. },
            difficulty: chart.into(),
            fingerprint: String::new(),
            bytes: 0,
            source: Source::Pack {
                song: song.into(),
                chart: chart.into(),
                branch,
                hash: String::new(),
            },
        };
        let mut library = vec![
            pick("Random.A", "IN", None),
            pick("Random.A", "HD", None),
            pick("Random.B", "LY", None),
        ];
        for i in 0..6 {
            library.push(pick("Random.A", "IN", Some(i)));
        }
        let mut b = Browser::default();
        b.refresh(&library);
        assert_eq!(b.visible.len(), 2);
        let first = &b.groups[0];
        assert_eq!(first.bases, [1, 0]);
        assert_eq!(first.chart(&library, "", None), 0);
        assert_eq!(first.chart(&library, "HD", Some(3)), 1);
        for i in 0..6 {
            assert_eq!(first.chart(&library, "IN", Some(i)), 3 + i as usize);
        }
        b.order = 2;
        b.dirty = true;
        b.refresh(&library);
        assert_eq!(b.visible, [1, 0]);
        b.search.text = "ly".into();
        b.dirty = true;
        b.refresh(&library);
        assert_eq!(b.visible, [1]);
        assert_eq!(b.groups[1].chart(&library, "LY", None), 2);
    }
}
