//! Chapter VIII / IX screens and the non-linear story scenes (appearance-only).
use super::*;
use library::rank;
use macroquad::prelude::*;

#[derive(Default, Clone, Copy)]
pub struct Piece { pub x: f32, pub y: f32, pub placed: bool }

pub struct Caps {
    pub ch8_sel: usize,
    pub ch8_scroll: f32,
    pub ch8_detail: bool,
    pub ch8_diff: usize,
    pub ch9_sel: Option<usize>,
    pub ch9_diff: usize,
    pub ch9_pan: Vec2,
    pub ch9_zoom: f32,
    pub ch9_moved: f32,
    pub ch9_phase: u8,
    pub fake_sel: usize,
    pub fake_diff: usize,
    pub pieces: [Piece; 6],
    pub puzzle_done: bool,
    pub puzzle_popup: bool,
    pub puzzle_yes: bool,
    pub deduct: usize,
    pub deduct_clock: f64,
    pub vbase: f32,
    pub vstage: u8,
    pub vdiff: usize,
    pub hold_skip: f32,
}
impl Default for Caps {
    fn default() -> Self {
        const START: [(f32, f32); 6] = [(160., 688.), (1330., 40.), (40., 60.), (36., 420.), (1320., 430.), (1320., 668.)];
        let mut pieces = [Piece::default(); 6];
        for (p, s) in pieces.iter_mut().zip(START) {
            p.x = s.0;
            p.y = s.1;
        }
        Self {
            ch8_sel: 0, ch8_scroll: 9999., ch8_detail: false, ch8_diff: 0,
            ch9_sel: None, ch9_diff: 0, ch9_pan: vec2(0., 260.), ch9_zoom: 0.21, ch9_moved: 0., ch9_phase: 0,
            fake_sel: 0, fake_diff: 0, pieces, puzzle_done: false, puzzle_popup: false, puzzle_yes: false,
            deduct: 0, deduct_clock: 0., vbase: 0., vstage: 0, vdiff: 0, hold_skip: 0.,
        }
    }
}

#[derive(Copy, Clone, PartialEq)]
enum Nk { Song(&'static str), Hex(&'static str), Note, Center }
#[derive(Copy, Clone)]
struct MNode { name: &'static str, x: f32, y: f32, k: Nk }

const P1: &[MNode] = &[
    MNode { name: "About The Universe", x: 57.7, y: 300.5, k: Nk::Song("AboutTheUniverse") },
    MNode { name: "Implexrough", x: 1672., y: 1502.6, k: Nk::Song("Implexrough") },
    MNode { name: "Evanescent", x: -1787.3, y: 1502.6, k: Nk::Song("Evanescent") },
    MNode { name: "Entrance to the Chaos", x: 3401.7, y: 1702.9, k: Nk::Song("EntrancetotheChaos") },
    MNode { name: "Exoplanetary Mirage", x: -3747.6, y: 1702.9, k: Nk::Song("ExoplanetaryMirage") },
    MNode { name: "True Home, True World", x: 57.7, y: -2103.6, k: Nk::Song("TrueHomeTrueWorldRework") },
    MNode { name: "破译：About The Universe", x: -922.5, y: 400.7, k: Nk::Hex("破译2·线索1") },
    MNode { name: "破译：About The Universe·线索一", x: 922.5, y: 400.7, k: Nk::Hex("破译2·鸠") },
    MNode { name: "破译：About The Universe·线索二", x: 1499., y: 200.3, k: Nk::Hex("破译3·线索1") },
    MNode { name: "归零", x: -1499., y: 200.3, k: Nk::Hex("破译3·吉诺") },
    MNode { name: "破译：Evanescent", x: -461.2, y: 2003.4, k: Nk::Hex("破译4") },
    MNode { name: "破译：Evanescent·线索一", x: -2767.5, y: 1602.7, k: Nk::Hex("破译2·鸠Alt") },
    MNode { name: "破译：Implexrough", x: 461.2, y: 2003.4, k: Nk::Hex("破译5") },
    MNode { name: "破译：Implexrough·线索一", x: 2536.8, y: 1602.7, k: Nk::Hex("破译3·吉诺") },
    MNode { name: "收获", x: 0., y: -400.7, k: Nk::Hex("收获") },
    MNode { name: "系外幻象", x: -3113.4, y: 1001.7, k: Nk::Hex("系外幻象") },
    MNode { name: "行与憩", x: -576.6, y: 1402.4, k: Nk::Hex("行与憩") },
    MNode { name: "D.O.M.E.", x: 576.6, y: 1402.4, k: Nk::Hex("破译2·线索1") },
    MNode { name: "Centre", x: 0., y: 1402.4, k: Nk::Center },
    MNode { name: "隼的笔记本", x: 3055.7, y: 1101.9, k: Nk::Note },
    MNode { name: "隼的笔记本·线索三", x: 2479.2, y: 901.5, k: Nk::Note },
    MNode { name: "隼的笔记本·线索二", x: 2017.9, y: 901.5, k: Nk::Note },
    MNode { name: "隼的笔记本·线索一", x: 1556.7, y: 901.5, k: Nk::Note },
    MNode { name: "自白 1", x: -1787.3, y: 901.5, k: Nk::Note },
    MNode { name: "自白 2", x: -1326.1, y: 901.5, k: Nk::Note },
    MNode { name: "自白·其三", x: -864.8, y: 901.5, k: Nk::Note },
    MNode { name: "音乐游戏Phigros", x: -403.6, y: 901.5, k: Nk::Note },
    MNode { name: "音乐游戏Phigros·线索一", x: 634.2, y: 901.5, k: Nk::Note },
    MNode { name: "关于：穹顶", x: 1095.5, y: 901.5, k: Nk::Note },
    MNode { name: "关于：PhigrOS", x: -2133.3, y: -100.2, k: Nk::Note },
    MNode { name: "关于：收藏品", x: 2133.3, y: -100.2, k: Nk::Note },
    MNode { name: "关于：像素塔", x: -2825.1, y: 300.5, k: Nk::Note },
    MNode { name: "关于：幽蓝边界", x: 2825.1, y: 300.5, k: Nk::Note },
    MNode { name: "关于：林泊", x: -2363.9, y: 1101.9, k: Nk::Note },
];
const P1_LINKS: &[(usize, usize)] = &[
    (0, 6), (0, 7), (6, 8), (7, 8), (8, 9), (6, 9), (6, 15), (7, 19), (7, 17), (15, 17), (15, 18),
    (17, 18), (15, 12), (18, 12), (12, 13), (19, 16), (16, 20), (16, 21), (9, 24), (9, 25), (24, 25),
    (24, 23), (23, 26), (25, 26), (26, 27), (27, 28), (28, 29), (29, 22), (9, 30), (22, 31), (8, 31),
    (6, 32), (7, 33), (8, 10), (10, 11), (11, 4), (10, 14), (14, 16), (13, 2), (12, 1), (1, 13),
];
const P2: &[MNode] = &[
    MNode { name: "Ametrine", x: -2250., y: 260., k: Nk::Song("Ametrine") },
    MNode { name: "Petrichor", x: -60., y: 560., k: Nk::Song("Petrichor") },
    MNode { name: "ハテ", x: 2220., y: 260., k: Nk::Song("ハテ") },
    MNode { name: "Desultory Signals", x: 2380., y: -640., k: Nk::Song("DesultorySignals") },
    MNode { name: "Message", x: -260., y: -800., k: Nk::Song("Message") },
    MNode { name: "What do you want more than a Happy ending?", x: -2420., y: -700., k: Nk::Song("WhatdoyouwantmorethanaHappyending") },
    MNode { name: "破译：Ametrine", x: -1240., y: -440., k: Nk::Hex("破译2·鸠Alt") },
    MNode { name: "破译：Petrichor", x: 960., y: -420., k: Nk::Hex("破译5") },
    MNode { name: "破译：Message", x: -1500., y: 760., k: Nk::Hex("破译3·吉诺") },
    MNode { name: "破译：Desultory Signals", x: 1340., y: 800., k: Nk::Hex("破译2·鸠") },
    MNode { name: "行与憩", x: 660., y: 1160., k: Nk::Hex("行与憩") },
    MNode { name: "收获", x: -820., y: 1180., k: Nk::Hex("收获") },
    MNode { name: "Centre", x: 0., y: 120., k: Nk::Center },
    MNode { name: "破译：Happy ending", x: -2780., y: 180., k: Nk::Hex("破译2·线索1") },
    MNode { name: "关于：终幕", x: 2900., y: 220., k: Nk::Note },
    MNode { name: "关于：信标", x: 120., y: 1320., k: Nk::Note },
];
const P2_LINKS: &[(usize, usize)] = &[
    (0, 6), (1, 7), (2, 7), (3, 9), (4, 7), (0, 8), (8, 11), (9, 10), (10, 11), (12, 6), (12, 7),
    (6, 0), (7, 5), (13, 0), (1, 12), (4, 12), (2, 12), (3, 12), (14, 2), (15, 10), (3, 7),
];

fn track_len(path: &str) -> Option<f32> {
    use rodio::Source;
    let path=data::resolve_audio(path);
    rodio::Decoder::try_from(fs::File::open(path).ok()?).ok()?.total_duration().map(|d|d.as_secs_f32())
}
fn clock_len(sec: Option<f32>) -> String {
    match sec { Some(v) => { let s = v.max(0.) as u32; format!("{:02}:{:02}", s / 60, s % 60) }, None => "--:--".into() }
}
fn seed_of(s: &str) -> u32 { s.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619)) }

/// Bilinear-free cropped texture blit: copies a source region into a destination rectangle.
#[allow(clippy::too_many_arguments)]
fn region(tex: &Texture2D, sx: f32, sy: f32, sw: f32, sh: f32, dx: f32, dy: f32, dw: f32, dh: f32, tint: Color) {
    let (tw, th) = (tex.width(), tex.height());
    let (u0, v0, u1, v1) = (sx / tw, sy / th, (sx + sw) / tw, (sy + sh) / th);
    let v = [
        Vertex::new(dx, dy, 0., u0, v0, tint), Vertex::new(dx + dw, dy, 0., u1, v0, tint),
        Vertex::new(dx + dw, dy + dh, 0., u1, v1, tint), Vertex::new(dx, dy + dh, 0., u0, v1, tint),
    ];
    draw_mesh(&Mesh { vertices: v.to_vec(), indices: vec![0, 1, 2, 0, 2, 3], texture: Some(tex.clone()) });
}

#[derive(Copy, Clone, PartialEq)]
enum DR { Stay, Back, Play, Diff(usize), Settings }

impl App {
    // ------------------------------------------------------------------ entry points
    pub fn enter_ch8(&mut self) {
        self.caps.ch8_detail = false;
        self.caps.ch8_diff = 2;
        self.caps.ch8_sel = 0;
        self.caps.ch8_scroll = 9999.;
        self.go(Ch8);
    }
    pub fn enter_ch9(&mut self, phase: u8) {
        self.caps.ch9_sel = None;
        self.caps.ch9_moved = 0.;
        self.caps.ch9_diff = 2;
        self.caps.ch9_phase = if phase == 0 { 0 } else { 1 };
        if phase == 0 {
            self.caps.ch9_pan = vec2(0., 180.);
            self.caps.ch9_zoom = 0.205;
            self.go(Ch9);
        } else {
            self.caps.ch9_pan = vec2(0., 40.);
            self.caps.ch9_zoom = 0.22;
            self.go(Ch9P2);
        }
    }
    fn start_song(&mut self, song: usize, diff: usize) {
        let d = diff.min(self.db.songs[song].charts.len() - 1);
        self.lib.song = song;
        self.lib.diff = d;
        self.begin_selection();
    }
    fn chapter_songs(&self, chapter: &str) -> Vec<usize> {
        self.db.songs.iter().enumerate().filter(|(_, s)| s.chapter == chapter).map(|(i, _)| i).collect()
    }

    // ------------------------------------------------------------------ chapter VIII
    pub fn ch8(&mut self) {
        let t = self.page_time;
        let songs = self.chapter_songs("MainStory8");
        if songs.is_empty() { self.go(Chapters); return; }
        let sel = self.caps.ch8_sel.min(songs.len() - 1);
        if self.caps.ch8_detail {
            let si = songs[sel];
            let d = self.caps.ch8_diff.min(self.db.songs[si].charts.len() - 1);
            match self.detail(si, d, 0, t) {
                DR::Back => { self.caps.ch8_detail = false; self.sound("歌曲详情关闭"); }
                DR::Play => self.start_song(si, d),
                DR::Diff(i) => { self.caps.ch8_diff = i; }
                DR::Settings => self.open_settings(1),
                DR::Stay => { return; }
            }
            return;
        }
        // --- horizontal cover strip ---
        bg("MainStory8_1Blur", 0.62);
        grid(t, 0.045);
        top_gradient(210., a(BLACK, 0.62), a(BLACK, 0.));
        bottom_gradient(210., a(BLACK, 0.), a(BLACK, 0.72));
        let target = 800. - (353. + sel as f32 * 646.);
        if self.caps.ch8_scroll > 9000. { self.caps.ch8_scroll = target; }
        self.caps.ch8_scroll += (target - self.caps.ch8_scroll) * (get_frame_time() * 9.).min(1.);
        let scroll = self.caps.ch8_scroll;
        let tops = [246., 338., 156., 282., 420., 186.];
        let mut open = None;
        for (i, &si) in songs.iter().enumerate() {
            let cx = 353. + i as f32 * 646. + scroll;
            if cx < -400. || cx > 2000. { continue; }
            let s = &self.db.songs[si];
            let d = self.caps.ch8_diff.min(s.charts.len() - 1);
            let (x, y) = (cx - 307., tops[i % tops.len()]);
            let chosen = i == sel;
            let hot = hover(x, y, 614., 324.);
            quad(x + 9., y + 12., 614., 324., 0., a(BLACK, 0.42));
            cover(s.art(d), x, y, 614., 324., 0., if chosen { WHITE } else { a(WHITE, if hot { 0.92 } else { 0.62 }) });
            gradient(x, y + 236., 614., 88., 0., a(BLACK, 0.), a(BLACK, 0.86));
            if chosen {
                for k in 0..4 { draw_rectangle_lines(x - 5. - k as f32, y - 5. - k as f32, 624. + k as f32 * 2., 334. + k as f32 * 2., 1.5, a(WHITE, 0.5 - k as f32 * 0.11)); }
            }
            fit(&s.title, x + 24., y + 286., 33., 430., if chosen { WHITE } else { a(WHITE, 0.86) });
            fit(&s.composer, x + 24., y + 312., 19., 430., a(WHITE, 0.68));
            let c = &s.charts[d];
            let tag = format!("{}  {}", c.difficulty.replace("_Error", "?"), c.level as u32);
            right(&tag, x + 590., y + 305., 24., diff_color(&c.difficulty));
            if clicked(x, y, 614., 324.) {
                if chosen { open = Some(i); } else { self.caps.ch8_sel = i; self.sound("Tap5"); }
            }
        }
        if key(KeyCode::Left) || key(KeyCode::Up) { self.caps.ch8_sel = (sel + songs.len() - 1) % songs.len(); }
        if key(KeyCode::Right) || key(KeyCode::Down) { self.caps.ch8_sel = (sel + 1) % songs.len(); }
        if open.is_some() || key(KeyCode::Enter) || key(KeyCode::Space) {
            self.caps.ch8_detail = true;
            self.sound("歌曲详情打开");
        }
        // header
        label("第 八 章", 168., 62., 21., CYAN_LIGHT);
        label("凌日潮汐", 166., 112., 50., WHITE);
        label("CHAPTER  VIII   /   TRANSIT TIDE", 168., 160., 16., a(WHITE, 0.55));
        center("←  →  选择曲目        Enter / 点击封面  查看详情", 800., 866., 20., a(WHITE, 0.62));
        if back() { self.go(Chapters); return; }
        if self.profile() { self.open_settings(1); }
    }

    // ------------------------------------------------------------------ shared detail panel
    /// style 0 = Chapter VIII card, style 1 = Chapter IX full-bleed illustration.
    fn detail(&mut self, si: usize, d: usize, style: u8, t: f32) -> DR {
        let (title, composer, illustrator, art, backdrop, diffname, level, charter, ncharts, len, best, seed) = {
            let s = &self.db.songs[si];
            let c = &s.charts[d];
            (s.title.clone(), s.composer.clone(), s.illustrator.clone(), s.art(d).to_string(),
             s.backdrop(d).to_string(), c.difficulty.clone(), c.level, c.charter.clone(),
             s.charts.len(), track_len(s.track(d)), self.cfg.best(s, d), seed_of(&s.title))
        };
        let accent = diff_color(&diffname);
        // Background
        if style == 1 {
            bg(&backdrop, 0.66);
            cover(&art, 500., -40., 1140., 980., 0., WHITE);
            horizontal_fade(330., 0., 330., 900., a(BLACK, 0.94), a(BLACK, 0.));
            top_gradient(170., a(BLACK, 0.55), a(BLACK, 0.));
            bottom_gradient(140., a(BLACK, 0.), a(BLACK, 0.7));
            grid(t, 0.03);
        } else {
            bg(&backdrop, 0.6);
            grid(t, 0.03);
            horizontal_fade(0., 0., 760., 900., a(BLACK, 0.5), a(BLACK, 0.));
            // slanted cover card
            let (cx, cy, cw, ch, sl) = (1166.4, 386.2, 975.6, 514.5, 138.);
            for k in 0..3 { quad(cx - cw / 2. - 8. - k as f32 * 5., cy - ch / 2. + 8. + k as f32 * 5., cw + 16., ch + 7., sl, a(BLACK, 0.16)); }
            cover(&art, cx - cw / 2., cy - ch / 2., cw, ch, sl, WHITE);
            gradient(cx - cw / 2., cy + ch / 2. - 92., cw, 92., sl, a(BLACK, 0.), a(BLACK, 0.55));
            right(&format!("{}   Lv.{}", diffname.replace("_Error", "?"), level as u32), cx + cw / 2. - 118., cy + ch / 2. + 4., 22., WHITE);
        }
        // Song name panel
        if style == 1 {
            image("C9SongNameBG", -20., 214., 1120., 214., a(WHITE, 0.92));
            gradient(-20., 214., 1120., 214., 0., a(BLACK, 0.28), a(BLACK, 0.28));
            fit(&title, 72., 300., 52., 720., WHITE);
            fit(&composer, 72., 354., 26., 640., a(WHITE, 0.8));
            quad(72., 390., 64., 5., 1., accent);
        } else {
            quad(-96., 240., 782., 166., 50., a(INK, 0.88));
            quad(-96., 240., 16., 166., 5., accent);
            fit(&title, 44., 296., 52., 420., WHITE);
            fit(&composer, 44., 354., 26., 404., a(WHITE, 0.78));
            let lv = if level == 0. { "?".to_string() } else { format!("{}", level as u32) };
            quad(462., 252., 200., 164., 52., WHITE);
            middle(&diffname.replace("_Error", "?"), 562., 300., 34., 160., INK);
            middle(&lv, 552., 372., 64., 150., INK);
        }
        // Hint / credit card
        let hy = if style == 1 { 404. } else { 430. };
        quad(24., hy, 560., 236., 36., a(INK, 0.80));
        label("Illustration", 58., hy + 34., 17., a(WHITE, 0.55));
        fit(&illustrator, 58., hy + 68., 26., 230., WHITE);
        label("Chart", 58., hy + 110., 17., a(WHITE, 0.55));
        fit(&charter, 58., hy + 144., 26., 230., WHITE);
        label("Music", 58., hy + 186., 17., a(WHITE, 0.55));
        fit(&composer, 58., hy + 216., 22., 240., WHITE);
        label("Waveform", 312., hy + 34., 17., a(WHITE, 0.55));
        let base = hy + 128.;
        for i in 0..30 {
            let bh = 4. + (((seed.wrapping_mul(i as u32 + 3) >> 3) % 63) as f32) * 0.4;
            let bx = 314. + i as f32 * 7.6;
            draw_rectangle(bx, base - bh, 4., bh * 2., a(accent, 0.42 + 0.42 * ((i % 5) as f32 / 4.)));
        }
        draw_line(312., base, 546., base, 1., a(WHITE, 0.25));
        label("Length", 312., hy + 168., 17., a(WHITE, 0.55));
        label(&clock_len(len), 312., hy + 204., 28., WHITE);
        right("Difficulty", 548., hy + 168., 17., a(WHITE, 0.55));
        right(&diffname.replace("_Error", "?"), 548., hy + 204., 28., accent);
        // Bottom bar
        let bar_y = 688.;
        let x0 = if style == 1 { 0. } else { 584.6 };
        let bar_w = if style == 1 { 916. } else { 860. };
        quad(x0, bar_y, bar_w, 79., 21., a(INK, 0.90));
        let dw = (346. / ncharts as f32).min(91.);
        let start = x0 + (346. - dw * ncharts as f32) * 0.5;
        let mut change = None;
        for i in 0..ncharts {
            let x = start + dw * i as f32;
            let on = i == d;
            let hot = hover(x, bar_y, dw, 79.);
            if on {
                if style == 1 { image("C9DifficultyBar", x - 13., bar_y - 13., dw + 26., 104., WHITE); }
                else { quad(x - 3., bar_y - 5., dw - 1., 88., 23., WHITE); }
            } else if hot {
                quad(x, bar_y + 2., dw - 2., 75., 21., a(WHITE, 0.14));
            }
            let col = if on && style != 1 { INK } else { WHITE };
            let c = &self.db.songs[si].charts[i];
            middle(&c.difficulty.replace("_Error", "?"), x + dw * 0.5 + 2., bar_y + 27., 22., dw - 8., col);
            middle(&if c.level == 0. { "?".into() } else { format!("{}", c.level as u32) }, x + dw * 0.5 - 3., bar_y + 57., 27., dw - 8., col);
            if !on && style != 1 { draw_rectangle(x + 10., bar_y + 72., dw - 20., 2., a(WHITE, 0.2)); }
            if clicked(x, bar_y, dw, 82.) && !on { change = Some(i); }
        }
        draw_line(x0 + 350., bar_y + 16., x0 + 350., bar_y + 63., 1., a(WHITE, 0.25));
        let (score_x, acc_x, rank_x) = if style == 1 { (738., 790., 866.) } else { (1256., 1300., 1396.) };
        if best.total > 0 {
            right(&format!("{:07}", best.score), score_x, bar_y + 43., 38., WHITE);
            middle(&format!("{:.2}%", best.accuracy * 100.), acc_x, bar_y + 44., 21., 120., a(WHITE, 0.84));
            rank(best, rank_x, bar_y + 38., 64.);
        } else {
            right("-------", score_x, bar_y + 43., 38., a(WHITE, 0.32));
            middle("--.--%", acc_x, bar_y + 44., 21., 120., a(WHITE, 0.32));
        }
        // Play
        let hov = hover(1365., 681., 235., 150.);
        quad(1372., 690., 228., 144., 44., a(BLACK, 0.35));
        quad(1365., 681., 235., 150., 44., if hov { CYAN_LIGHT } else { WHITE });
        draw_triangle_lines(vec2(1470., 726.), vec2(1470., 786.), vec2(1522., 756.), 6., INK);
        let mut result = DR::Stay;
        if clicked(1365., 681., 235., 150.) || key(KeyCode::Space) || key(KeyCode::Enter) { result = DR::Play; }
        // Difficulty hotkeys
        if let Some(i) = change { return DR::Diff(i); }
        if key(KeyCode::Right) && d + 1 < ncharts { return DR::Diff(d + 1); }
        if key(KeyCode::Left) && d > 0 { return DR::Diff(d - 1); }
        if corner("back", true) || escape() { return DR::Back; }
        if self.profile() { return DR::Settings; }
        result
    }

    // ------------------------------------------------------------------ chapter IX map
    pub fn ch9(&mut self) {
        let t = self.page_time;
        let phase = if self.scene == Ch9P2 { 1 } else { 0 };
        let (nodes, links) = if phase == 0 { (P1, P1_LINKS) } else { (P2, P2_LINKS) };
        // camera input
        let dt = get_frame_time().min(0.05);
        let dr = drag();
        if dr != Vec2::ZERO {
            self.caps.ch9_pan -= dr / self.caps.ch9_zoom;
            self.caps.ch9_moved += dr.length();
        }
        let wheel = mouse_wheel();
        if wheel.1 != 0. {
            self.caps.ch9_zoom = (self.caps.ch9_zoom * (1. + wheel.1 * 0.09)).clamp(0.14, 0.72);
        }
        let speed = 900. / self.caps.ch9_zoom * dt;
        if key(KeyCode::A) || key(KeyCode::Left) { self.caps.ch9_pan.x -= speed; }
        if key(KeyCode::D) || key(KeyCode::Right) { self.caps.ch9_pan.x += speed; }
        if key(KeyCode::W) || key(KeyCode::Up) { self.caps.ch9_pan.y -= speed; }
        if key(KeyCode::S) || key(KeyCode::Down) { self.caps.ch9_pan.y += speed; }
        let pan = self.caps.ch9_pan;
        let zoom = self.caps.ch9_zoom;
        let to_screen = |wx: f32, wy: f32| vec2(800. + (wx - pan.x) * zoom, 450. + (wy - pan.y) * zoom);
        // background
        if phase == 0 {
            full_rect(color_u8!(6, 10, 22, 255));
            let off = -pan * 0.12;
            image("Dome_BG", off.x.clamp(-160., 160.) - 380., off.y.clamp(-90., 90.) - 60., 2360., 1180., color_u8!(64, 100, 176, 255));
            full_rect(a(color_u8!(6, 10, 22, 255), 0.42));
            grid(t, 0.028);
        } else {
            full_rect(color_u8!(5, 8, 16, 255));
            let off = -pan * 0.1;
            image("NoiseBgSky", off.x.clamp(-120., 120.) - 200., off.y.clamp(-80., 80.) - 100., 2000., 1100., color_u8!(120, 150, 220, 255));
            full_rect(a(color_u8!(5, 8, 16, 255), 0.5));
            grid(t, 0.022);
        }
        // links
        let sides = |k: Nk| -> (f32, f32) {
            match k { Nk::Song(_) => (1312., 655.), Nk::Hex(_) => (508., 456.), Nk::Note => (104., 88.), Nk::Center => (228., 210.) }
        };
        for &(ia, ib) in links {
            if ia >= nodes.len() || ib >= nodes.len() { continue; }
            let pa = to_screen(nodes[ia].x, nodes[ia].y);
            let pb = to_screen(nodes[ib].x, nodes[ib].y);
            if !(-200.0..1800.).contains(&pa.x) && !(-200.0..1800.).contains(&pb.x) { continue; }
            draw_line(pa.x, pa.y, pb.x, pb.y, 1.6, a(CYAN_LIGHT, 0.20));
        }
        // nodes
        let mut action: Option<usize> = None;
        for (i, n) in nodes.iter().enumerate() {
            let (w, h) = sides(n.k);
            let (sw, sh) = (w * zoom, h * zoom);
            let c = to_screen(n.x, n.y);
            let (x, y) = (c.x - sw * 0.5, c.y - sh * 0.5);
            if x > 1700. || x + sw < -100. || y > 1000. || y + sh < -100. { continue; }
            let rect_hot = hover(x - 8., y - 8., sw + 16., sh + 20.);
            match n.k {
                Nk::Song(id) => {
                    let idx = self.db.find(id);
                    let s = &self.db.songs[idx];
                    let d = s.diff("IN");
                    quad(x + 6., y + 8., sw, sh, 0., a(BLACK, 0.5));
                    cover(s.art(d), x, y, sw, sh, 0., if rect_hot { WHITE } else { a(WHITE, 0.86) });
                    draw_rectangle_lines(x - 2., y - 2., sw + 4., sh + 4., 1., a(CYAN_LIGHT, if rect_hot { 0.95 } else { 0.35 }));
                    if rect_hot {
                        let accent = diff_color(&s.charts[d].difficulty);
                        middle(&s.title, c.x, y + sh + 20., 18., 560., WHITE);
                        if sw > 200. { right(&format!("{} {}", s.charts[d].difficulty, s.charts[d].level as u32), x + sw - 6., y + sh - 12., 15., accent); }
                    }
                    if rect_hot && clicked(x - 8., y - 8., sw + 16., sh + 20.) && self.caps.ch9_moved < 6. {
                        self.caps.ch9_sel = Some(idx);
                        self.caps.ch9_diff = d;
                        self.sound("歌曲详情打开");
                    }
                }
                Nk::Hex(tex) => {
                    let tint = if rect_hot { WHITE } else { a(WHITE, 0.82) };
                    icon(tex, c.x, c.y, sw * 1.04, tint);
                    if rect_hot {
                        middle(n.name, c.x, y + sh + 16., 14., 420., WHITE);
                    }
                    if rect_hot && clicked(x - 8., y - 8., sw + 16., sh + 20.) && self.caps.ch9_moved < 6. {
                        action = Some(i);
                    }
                }
                Nk::Center => {
                    icon("Center", c.x, c.y, sw, if rect_hot { WHITE } else { a(WHITE, 0.8) });
                    if rect_hot && clicked(x - 8., y - 8., sw + 16., sh + 20.) && self.caps.ch9_moved < 6. {
                        self.caps.ch9_pan = vec2(n.x, n.y);
                    }
                }
                Nk::Note => {
                    let pw = 100. * zoom.max(0.36) * 1.3;
                    let ph = 84. * zoom.max(0.36) * 1.3;
                    if rect_hot {
                        quad(c.x - pw * 0.5 - 6., c.y - ph * 0.5 - 6., pw + 12., ph + 12., 12., a(CYAN_LIGHT, 0.16));
                    }
                    icon("ch9_file_icon", c.x, c.y, ph, if rect_hot { WHITE } else { a(WHITE, 0.62) });
                    if rect_hot {
                        middle(n.name, c.x, c.y + ph * 0.5 + 18., 14., 420., WHITE);
                    }
                    if rect_hot && clicked(x - 8., y - 8., sw + 16., sh + 20.) && self.caps.ch9_moved < 6. {
                        action = Some(i);
                    }
                }
            }
        }
        if let Some(i) = action { self.notice(format!("{}  （剧情收集品，仅还原界面）", nodes[i].name)); }
        if !is_mouse_button_down(MouseButton::Left) { self.caps.ch9_moved = 0.; }
        // Open detail overlay
        if let Some(si) = self.caps.ch9_sel {
            let d = self.caps.ch9_diff.min(self.db.songs[si].charts.len() - 1);
            match self.detail(si, d, 1, t) {
                DR::Back => { self.caps.ch9_sel = None; self.sound("Tap2"); }
                DR::Play => { self.caps.ch9_sel = None; self.start_song(si, d); }
                DR::Diff(i) => { self.caps.ch9_diff = i; }
                DR::Settings => self.open_settings(1),
                DR::Stay => {}
            }
            return;
        }
        // HUD
        top_gradient(150., a(BLACK, 0.7), a(BLACK, 0.));
        bottom_gradient(110., a(BLACK, 0.), a(BLACK, 0.7));
        label(if phase == 0 { "第 九 章" } else { "第 九 章  ·  第 二 相" }, 150., 58., 21., CYAN_LIGHT);
        label(if phase == 0 { "穹顶孤舟" } else { "穹顶之下" }, 148., 106., 44., WHITE);
        if phase == 0 {
            quad(730., 26., 170., 46., 12., a(INK, 0.86));
            center("进入第二相  ▼", 815., 50., 20., if hover(730., 26., 170., 46.) { CYAN_LIGHT } else { WHITE });
            if clicked(730., 26., 170., 46.) { self.enter_ch9(1); return; }
        } else {
            quad(716., 26., 168., 46., 12., a(INK, 0.86));
            center("▲  返回第一相", 800., 50., 20., if hover(716., 26., 168., 46.) { CYAN_LIGHT } else { WHITE });
            if clicked(716., 26., 168., 46.) { self.enter_ch9(0); return; }
        }
        right("拖动平移  ·  滚轮缩放  ·  点击曲目查看详情", 1536., 866., 19., a(WHITE, 0.66));
        if corner("back", true) || escape() { self.go(Chapters); return; }
        if self.profile() { self.open_settings(1); }
    }

    // ------------------------------------------------------------------ chapter IX fake challenge
    pub fn ch9_fake(&mut self) {
        let t = self.page_time;
        let pool = ["Ametrine", "Petrichor", "DesultorySignals"];
        let sel = self.caps.fake_sel % 2;
        let si = self.db.find(pool[sel]);
        let s = &self.db.songs[si];
        let d = self.caps.fake_diff.min(s.charts.len() - 1);
        bg(s.backdrop(d), 0.62);
        grid(t, 0.035);
        horizontal_fade(0., 0., 760., 900., a(BLACK, 0.5), a(BLACK, 0.));
        // big cover (right, slightly shifted than standard selector)
        let (cx, cy, cw, ch, sl) = (1149.4, 448.06, 975.6, 514.5, 138.);
        for k in 0..3 { quad(cx - cw / 2. - 8. - k as f32 * 5., cy - ch / 2. + 8. + k as f32 * 5., cw + 16., ch + 7., sl, a(BLACK, 0.16)); }
        cover(s.art(d), cx - cw / 2., cy - ch / 2., cw, ch, sl, WHITE);
        gradient(cx - cw / 2., cy + ch / 2. - 90., cw, 90., sl, a(BLACK, 0.), a(BLACK, 0.5));
        // selected song panel (left)
        quad(-70., 271., 740., 144., 44., a(INK, 0.88));
        let accent = diff_color(&s.charts[d].difficulty);
        quad(-70., 271., 14., 144., 4., accent);
        fit(&s.title, 40., 326., 46., 440., WHITE);
        fit(&s.composer, 40., 374., 23., 420., a(WHITE, 0.78));
        let lv = if s.charts[d].level == 0. { "?".to_string() } else { format!("{}", s.charts[d].level as u32) };
        quad(518., 280., 192., 158., 50., WHITE);
        middle(&s.charts[d].difficulty.replace("_Error", "?"), 616., 326., 32., 150., INK);
        middle(&lv, 606., 394., 60., 140., INK);
        // top bar
        quad(156., -36., 706., 118., 34., a(INK, 0.92));
        label("特 殊 课 题", 202., 42., 30., WHITE);
        label("LIFE  LIMIT  CHALLENGE   /   CHAPTER  IX", 204., 68., 15., a(CYAN_LIGHT, 0.85));
        // level tabs bar
        let bar_y = 688.;
        quad(644.6, bar_y, 700., 79., 21., a(INK, 0.90));
        let n = s.charts.len();
        let dw = (346. / n as f32).min(91.);
        let start = 644.6 + (346. - dw * n as f32) * 0.5;
        for i in 0..n {
            let x = start + dw * i as f32;
            let on = i == d;
            if on { quad(x - 3., bar_y - 5., dw - 1., 88., 23., WHITE); }
            else if hover(x, bar_y, dw, 79.) { quad(x, bar_y + 2., dw - 2., 75., 21., a(WHITE, 0.14)); }
            let col = if on { INK } else { WHITE };
            let c = &s.charts[i];
            middle(&c.difficulty.replace("_Error", "?"), x + dw * 0.5 + 2., bar_y + 27., 22., dw - 8., col);
            middle(&if c.level == 0. { "?".into() } else { format!("{}", c.level as u32) }, x + dw * 0.5 - 3., bar_y + 57., 27., dw - 8., col);
            if clicked(x, bar_y, dw, 82.) { self.caps.fake_diff = i; }
        }
        // fake challenge bar with three slots
        quad(688., 463., 879., 137., 39., a(INK, 0.96));
        quad(688., 463., 879., 4., 2., a(CYAN_LIGHT, 0.55));
        let covers = [Some(self.db.find("Ametrine")), Some(self.db.find("Petrichor")), None];
        for (j, slot) in covers.iter().enumerate() {
            let sx = 945.6 + 240.2 * j as f32;
            let (sw, sh) = (280., 148.);
            let (x, y) = (sx - sw * 0.5, 531.4 - sh * 0.5);
            quad(x, y, sw, sh, 38., a(WHITE, 0.1));
            if let Some(id) = slot {
                let cs = &self.db.songs[*id];
                cover(cs.cover.as_str(), x, y, sw, sh, 38., a(WHITE, 0.9));
            } else {
                middle("？ ？ ？", sx, 534., 30., 220., a(WHITE, 0.6));
            }
        }
        // life badge + bar
        let (lx, ly) = (851.6, 624.4);
        quad(lx - 34., ly - 62., 680., 38., 10., a(INK, 0.86));
        for i in 0..30 { draw_rectangle(lx + 92. + i as f32 * 19., ly - 8., 12., 16., a(PINK, 0.85 - i as f32 * 0.012)); }
        icon("life badge_000", lx, ly, 118., WHITE);
        label("LIFE", lx + 86., ly - 22., 16., a(WHITE, 0.7));
        // Play
        let hov = hover(1365., 681., 235., 150.);
        quad(1372., 690., 228., 144., 44., a(BLACK, 0.35));
        quad(1365., 681., 235., 150., 44., if hov { CYAN_LIGHT } else { WHITE });
        icon("Challenge Start", 1502., 756., 86., INK);
        if clicked(1365., 681., 235., 150.) || key(KeyCode::Space) || key(KeyCode::Enter) { self.start_song(si, d); return; }
        // switch songs
        if key(KeyCode::Left) || key(KeyCode::A) { self.caps.fake_sel = (sel + 1) % 2; self.caps.fake_diff = 2; }
        if key(KeyCode::Right) || key(KeyCode::D) { self.caps.fake_sel = (sel + 1) % 2; self.caps.fake_diff = 2; }
        if button("切换曲目", 664., 800., 168., 52., false) { self.caps.fake_sel = (sel + 1) % 2; self.caps.fake_diff = 2; self.sound("Tap5"); }
        if corner("back", true) || escape() { self.enter_ch9(0); return; }
        if self.profile() { self.open_settings(1); }
    }

    // ------------------------------------------------------------------ chapter IX puzzle gate
    /// Target rectangles of the six gate fragments, in 1600 x 900 canvas coordinates.
    const SLOTS: [(f32, f32, f32, f32); 6] = [
        (678.4, 18.6, 362., 125.), (563., 19., 216., 330.), (760.2, 150.1, 280., 320.),
        (563., 305.7, 293., 239.), (793., 356.9, 247., 354.), (562., 547., 236., 164.),
    ];
    pub fn puzzle(&mut self) {
        let t = self.page_time;
        full_rect(color_u8!(4, 6, 10, 255));
        image("NoiseBgSky", -80., -40., 1760., 980., color_u8!(70, 90, 140, 255));
        full_rect(a(color_u8!(4, 6, 10, 255), 0.55));
        // the gate
        let gh = 880.;
        let gw = gh * 2048. / 1367.;
        image("Gate_N", 800. - gw * 0.5, 20., gw, gh, a(WHITE, 0.9));
        if self.caps.puzzle_done {
            // completed: glowing gate with the face plate assembled
            let pulse = 0.72 + 0.28 * (t * 2.2).sin().abs();
            image("Gate_F", 800. - gw * 0.5, 20., gw, gh, a(WHITE, 0.72 * pulse));
            let tex = texture("Gate_F_Light");
            let (sx, sy, sw, sh) = (61., 0., 918., 1331.);
            let (rx, ry, rw, rh) = (562., 18., 478., 693.);
            region(&tex, sx, sy, sw, sh, rx, ry, rw, rh, WHITE);
            draw_rectangle_lines(rx - 1., ry - 1., rw + 2., rh + 2., 1.5, a(CYAN_LIGHT, 0.6 * pulse));
            if self.caps.puzzle_popup {
                self.puzzle_popup();
            } else {
                center("点击门扉", 800., 800., 26., a(WHITE, 0.75 + 0.2 * (t * 2.4).sin()));
                if clicked(563., 19., 478., 693.) || key(KeyCode::Enter) || key(KeyCode::Space) {
                    self.caps.puzzle_popup = true;
                    self.sound("拼图弹出确认窗口音效");
                }
            }
        } else {
            // floating fragments
            let tex = texture("Gate_F_Light");
            let (sx, sy, sw, sh) = (61., 0., 918., 1331.);
            let (rx, ry, rw, rh) = (562., 18., 478., 693.);
            for i in 0..6 {
                let (tx, ty, tw, th) = Self::SLOTS[i];
                draw_rectangle_lines(tx, ty, tw, th, 1., a(CYAN_LIGHT, 0.28));
            }
            let mut dragging = None;
            let mut picked = false;
            let m = mouse();
            for i in 0..6 {
                let p = &mut self.caps.pieces[i];
                let (_, _, tw, th) = Self::SLOTS[i];
                let hot = hover(p.x, p.y, tw, th) || (is_mouse_button_down(MouseButton::Left) && Rect::new(p.x, p.y, tw, th).contains(m));
                if !p.placed && is_mouse_button_down(MouseButton::Left) && (hot || dragging.is_some()) {
                    if dragging.is_none() && Rect::new(p.x, p.y, tw, th).contains(m) { dragging = Some(i); picked = true; }
                }
                if dragging == Some(i) { p.x = m.x - tw * 0.5; p.y = m.y - th * 0.5; }
            }
            if picked { self.sound("拼图单击选择图块"); }
            if !is_mouse_button_down(MouseButton::Left) {
                for i in 0..6 {
                    let p = &mut self.caps.pieces[i];
                    if p.placed { continue; }
                    let (tx, ty, _, _) = Self::SLOTS[i];
                    if (p.x - tx).abs() < 46. && (p.y - ty).abs() < 46. {
                        p.x = tx; p.y = ty; p.placed = true;
                        let last = self.caps.pieces.iter().all(|q| q.placed);
                        self.sound(if last { "拼图拼最后一个图块" } else { "拼图拼单个图块" });
                    }
                }
            }
            for i in 0..6 {
                let p = self.caps.pieces[i];
                let (tx, ty, tw, th) = Self::SLOTS[i];
                // each piece samples its own sub-rectangle of the hidden plate
                let smx = sx + (tx - rx) / rw * sw;
                let smy = sy + (ty - ry) / rh * sh;
                let smw = tw / rw * sw;
                let smh = th / rh * sh;
                let dx = if p.placed { tx } else { p.x };
                let dy = if p.placed { ty } else { p.y };
                quad(dx + 5., dy + 7., tw, th, 0., a(BLACK, 0.45));
                region(&tex, smx, smy, smw, smh, dx, dy, tw, th, if p.placed { WHITE } else { a(WHITE, 0.92) });
                if !p.placed {
                    draw_rectangle_lines(dx, dy, tw, th, 1.5, a(CYAN_LIGHT, 0.5));
                }
            }
            if self.caps.pieces.iter().all(|p| p.placed) || key(KeyCode::Enter) {
                self.caps.puzzle_done = true;
                self.sound("拼图完成后环境音循环");
            }
            label("将六块碎片拖回门扉", 70., 872., 21., a(WHITE, 0.7));
            if key(KeyCode::S) { self.caps.puzzle_done = true; }
        }
        if key(KeyCode::Escape) || is_mouse_button_pressed(MouseButton::Right) {
            self.caps.puzzle_popup = false;
            self.caps.puzzle_done = false;
            self.caps.puzzle_yes = false;
            let mut fresh = Caps::default();
            std::mem::swap(&mut fresh.pieces, &mut self.caps.pieces);
            self.enter_ch9(0);
        }
    }
    fn puzzle_popup(&mut self) {
        let m = mouse();
        let b = bounds();
        full_rect(a(BLACK, 0.72));
        image("PopupBG0", b.x, 200., b.w, 600., color_u8!(10, 12, 16, 255));
        image("PopupBG1", b.x, 180., b.w, 500., WHITE);
        draw_rectangle(b.x, 150., b.w, 46., a(color_u8!(8, 10, 14, 255), 0.92));
        draw_rectangle(b.x, 650., b.w, 46., a(color_u8!(8, 10, 14, 255), 0.92));
        center("警 告", 800., 232., 34., a(PINK, 0.95));
        center("接下来的内容包含可能令人不适的图像/声音内容。", 800., 304., 27., WHITE);
        center("你可以选择点击“是”后将其放置3分钟，仍可跳过内容且不影响接下来的游戏进程。", 800., 346., 22., a(WHITE, 0.82));
        image("PopupButtonBGLine", b.x, 612., b.w, 52., a(WHITE, 0.8));
        let (no, yes) = (hover(571., 592., 229., 96.), hover(800., 592., 229., 96.));
        middle("否", 686., 638., 28., 160., if no { CYAN_LIGHT } else { WHITE });
        middle("是", 914., 638., 28., 160., if yes { CYAN_LIGHT } else { WHITE });
        if m.x < 800. {
            center("内容警告  ·  迈出这一步，就再也不能反悔了。  ·  要继续吗？", 800., 710., 20., a(WHITE, 0.45));
        } else {
            center("内容警告  ·  迈出这一步，就再也不能反悔了。  ·  要继续吗？", 800., 710., 20., a(WHITE, 0.75));
        }
        if clicked(571., 592., 229., 96.) || (escape()) { self.caps.puzzle_popup = false; }
        if clicked(800., 592., 229., 96.) {
            self.caps.puzzle_popup = false;
            self.caps.puzzle_done = false;
            self.caps.puzzle_yes = true;
            let mut fresh = Caps::default();
            std::mem::swap(&mut fresh.pieces, &mut self.caps.pieces);
            self.caps.puzzle_yes = false;
            self.sound("拼图点击继续故障音");
            self.enter_deduct();
        }
    }

    // ------------------------------------------------------------------ deduction sequence
    pub fn enter_deduct(&mut self) {
        self.caps.deduct = 0;
        self.caps.deduct_clock = 0.;
        self.go(Deduct);
    }
    pub fn enter_deduct_end(&mut self) {
        self.go(DeductEnd);
    }
    pub fn deduct(&mut self) {
        const LINES: &[&str] = &[
            "天空的尽头，幽蓝色侵吞着这片临时构起的世界。",
            "鸠站在列车站台边缘。",
            "她看到一辆列车，从天边驶来。",
            "列车靠站，车门打开，一只穿着雪地靴的脚迈上站台。",
            "隼：鸠。",
            "鸠：哥哥！",
            "隼：你该走了。",
            "鸠：可是我才找到你。",
            "隼：分离不过须臾，相信我，人们终会再相见。",
            "鸠：在那个，叫现实的世界吗。",
            "隼：没错。",
            "隼：鸠的故事才刚刚开始，跟着它离开吧。",
            "鸠陷入沉默，豆大泪珠盈满眼眶。",
            "她想起来了，原来自己再也见不到哥哥了。",
            "隼：别哭啊，我们不是说好了吗？",
            "隼：不管怎么样，都要好好活下去。",
            "机械蝴蝶飞起，轻轻落在鸠的手上。",
        ];
        let t = self.page_time;
        let idx = self.caps.deduct.min(LINES.len() - 1);
        let fade = ((t - self.caps.deduct_clock as f32) / 0.45).clamp(0., 1.);
        full_rect(color_u8!(4, 6, 12, 255));
        let arts = ["NoiseBgSky", "现实", "再见", "超现实", "混沌入口", "穹顶孤舟"];
        let art = arts[(idx * 5 / LINES.len()).min(arts.len() - 1)];
        full_cover(art, a(WHITE, 0.62));
        full_rect(a(color_u8!(5, 8, 16, 255), 0.34));
        bottom_gradient(380., a(BLACK, 0.), a(BLACK, 0.92));
        grid(t, 0.025);
        label("第 九 章  ·  演 绎", 70., 70., 22., a(CYAN_LIGHT, 0.85));
        right(&format!("{:02}  /  {:02}", idx + 1, LINES.len()), 1530., 70., 20., a(WHITE, 0.55));
        let line = LINES[idx];
        let size = 34.;
        let per = ((1160. / (size * 1.02)) as usize).max(8);
        let chars: Vec<char> = line.chars().collect();
        let rows: Vec<String> = chars.chunks(per).map(|c| c.iter().collect()).collect();
        let top = 430. - rows.len() as f32 * size * 0.72;
        for (j, row) in rows.iter().enumerate() {
            middle(row, 800., top + j as f32 * size * 1.55, size, 1160., a(WHITE, fade));
        }
        let b = bounds();
        draw_rectangle(b.x, b.bottom()-32., b.w * fade, 4., a(CYAN_LIGHT, 0.7));
        center("点击 / 空格  继续        Esc  跳过", 800., 858., 18., a(WHITE, 0.45));
        if hit() || key(KeyCode::Right) {
            if idx + 1 >= LINES.len() { self.enter_deduct_end(); return; }
            self.caps.deduct = idx + 1;
            self.caps.deduct_clock = t as f64;
            self.sound(match idx + 1 {
                2 => "演绎转场音_2 火车音效",
                3 => "演绎转场音_3 靴子",
                _ => "文字浮现音效",
            });
        } else if key(KeyCode::Left) && idx > 0 {
            self.caps.deduct = idx - 1;
            self.caps.deduct_clock = t as f64;
        } else if escape() {
            self.enter_deduct_end();
        }
    }
    pub fn deduct_end(&mut self) {
        let t = self.page_time;
        if self.caps.vstage == 0 {
            let vt = (t - self.caps.vbase).max(0.);
            let done = match self.video.as_mut().map(|v| v.draw(vt)) {
                Some(Ok(d)) => d,
                Some(Err(e)) => { self.notice(e); true }
                None => true,
            };
            // skip pill (top-left)
            let holding = is_mouse_button_down(MouseButton::Left) || is_key_down(KeyCode::Space) || is_key_down(KeyCode::Enter);
            if holding { self.caps.hold_skip += get_frame_time(); } else { self.caps.hold_skip = 0.; }
            let k = (self.caps.hold_skip / 0.9).clamp(0., 1.);
            quad(52., 18., 510., 104., 28., a(BLACK, 0.55));
            quad(52., 18., 510. * k, 104., 28. * k, a(CYAN_LIGHT, 0.45));
            fit("长按以跳过", 100., 68., 34., 300., a(WHITE, 0.9));
            right("Hold to skip", 534., 66., 20., a(WHITE, 0.6));
            if done || k >= 1. {
                self.caps.vstage = 1;
                self.video = None;
                self.sound("演绎转场音_4");
            }
            return;
        }
        // staff roll
        bg("MainStory9Blur", 0.7);
        grid(t, 0.03);
        top_gradient(180., a(BLACK, 0.7), a(BLACK, 0.));
        bottom_gradient(160., a(BLACK, 0.), a(BLACK, 0.8));
        center("第 九 章  ·  终 演", 800., 86., 34., WHITE);
        center("STAFF", 800., 134., 20., a(CYAN_LIGHT, 0.75));
        let lines: Vec<&str> = self.db.credits.first().map(|c| c.lines().filter(|l| !l.trim().is_empty()).collect()).unwrap_or_default();
        let scroll = 200. + 46. * t;
        for (i, l) in lines.iter().enumerate() {
            let y = scroll + i as f32 * 46.;
            if y < 170. || y > 880. { continue; }
            let fade = ((y - 170.) / 70.).min(((880. - y) / 70.).clamp(0., 1.)).clamp(0., 1.);
            middle(l.trim(), 800., y, 26., 1160., a(WHITE, fade));
        }
        center("点击返回                  长按 / 空格  继续", 800., 866., 18., a(WHITE, 0.45));
        if hit() || escape() { self.enter_ch9(1); }
    }

    // ------------------------------------------------------------------ Desultory Signals intro
    pub fn ds_open(&mut self, name: &str, stage: u8) {
        self.caps.vstage = stage;
        self.caps.vbase = self.page_time;
        self.video = Some(Video::open(&format!("assets/video/{name}.mp4")));
    }

    pub fn ds_intro(&mut self) {
        let vt = (self.page_time - self.caps.vbase).max(0.);
        let mut done = true;
        match self.video.as_mut().map(|v| v.draw(vt)) {
            Some(Ok(d)) => done = d,
            Some(Err(e)) => { self.notice(e); }
            None => {}
        }
        if self.caps.vstage == 1 {
            // four hidden difficulty cut-outs, positioned as in the original 2560 x 1920 canvas
            let labels = ["EZ", "HD", "IN", "AT"];
            let xs = [456.3, 695.6, 918.8, 1141.3];
            for i in 0..labels.len() {
                let (x, y) = (xs[i] - 80., 454. - 39.);
                let hot = hover(x, y, 160., 78.);
                if hot {
                    quad(x, y, 160., 78., 22., a(CYAN_LIGHT, 0.2));
                    draw_rectangle_lines(x, y, 160., 78., 2., a(CYAN_LIGHT, 0.9));
                }
                if hot && clicked(x, y, 160., 78.) {
                    let src = ["ds unlockEZ", "ds unlockHD", "ds unlockIN", "ds unlockAT"][i];
                    self.ds_open(src, 2);
                    self.caps.vdiff = i;
                    self.sound("Tap1");
                    return;
                }
            }
            if done {
                self.ds_open("ds unlockDifficulties", 1);
            }
        } else if done {
            if self.caps.vstage == 0 { self.ds_open("ds unlockDifficulties", 1); }
            else if self.caps.vstage == 2 { self.enter_ch9(0); return; }
        }
        top_gradient(140., a(BLACK, 0.55), a(BLACK, 0.));
        if self.caps.vstage == 2 && !done {
            let name = ["EZ", "HD", "IN", "AT"][self.caps.vdiff.min(3)];
            quad(60., 24., 150., 46., 12., a(BLACK, 0.4));
            middle(name, 132., 48., 24., 120., WHITE);
        } else if self.caps.vstage == 1 {
            center("点击画面中的难度选择，观看对应的解锁影片", 800., 862., 20., a(WHITE, 0.72));
        }
        if escape() || is_mouse_button_pressed(MouseButton::Right) { self.enter_ch9(0); }
    }

    // ------------------------------------------------------------------ Distorted Fate unlock (scene 27)
    pub fn enter_df(&mut self) {
        self.go(Event(27));
        self.df_open("DF_Touch2Start", 0);
    }
    pub fn df_open(&mut self, name: &str, stage: u8) {
        self.caps.vstage = stage;
        self.caps.vbase = self.page_time;
        self.video = Some(Video::open(&format!("assets/video/{name}.mp4")));
    }
    pub fn df_event(&mut self) {
        let vt = (self.page_time - self.caps.vbase).max(0.);
        let done;
        match self.video.as_mut().map(|v| v.draw(vt)) {
            Some(Ok(d)) => done = d,
            Some(Err(e)) => { self.notice(e); done = true; }
            None => done = true,
        }
        if self.caps.vstage == 0 {
            center("点击屏幕开始", 800., 820., 28., a(WHITE, 0.65 + 0.35 * (self.page_time * 2.6).sin()));
            if done { self.df_open("DF_Touch2Start", 0); return; }
            if hit() { self.sound("Tap1"); self.df_open("DF_Unlock", 1); }
        } else {
            let holding = is_mouse_button_down(MouseButton::Left) || is_key_down(KeyCode::Space);
            if holding { self.caps.hold_skip += get_frame_time(); } else { self.caps.hold_skip = 0.; }
            if self.caps.hold_skip > 0.9 || done || key(KeyCode::Enter) { self.caps.hold_skip = 0.; self.enter_ch8(); return; }
        }
        if escape() || is_mouse_button_pressed(MouseButton::Right) { self.caps.hold_skip = 0.; self.enter_ch8(); }
    }
    // ------------------------------------------------------------------ DS unlock placeholder (scene 32)
    pub fn ds_unlock(&mut self) {
        full_rect(BLACK);
        if !self.gallery && (self.page_time > 0.9 || hit() || escape()) { self.enter_ch9(0); }
    }
}
