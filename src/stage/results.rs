//! Single-song results. The cover and three score plates share a 15° edge.
//! All measurements below are in the 1920×1080 reference canvas.
use super::*;

#[derive(Clone, Copy)]
struct Layout {
    art: Plate,
    score: Plate,
    summary: Plate,
    counts: Plate,
    unit: f32,
    controls: f32,
}

impl Layout {
    fn at(b: Rect, time: f32) -> Self {
        let (sx, sy) = (b.w / 1920., b.h / 1080.);
        // The play report and corner buttons scale independently. Bound the
        // two scale factors so a tablet never loses the outer slanted edges.
        let unit = (sx.powf(0.6) * sy.powf(0.4)).min(b.w / 1800.).min(b.h / 924.);
        let controls = (sx.powf(0.4) * sy.powf(0.6)).min(b.w / 1600.).min(b.h / 1010.);
        let dx = (b.w * 0.5 + 890. * unit) * (1. - ease(time / 0.59));
        let origin = b.center() + vec2(dx, 0.);
        // Scene sizes include the diagonal overhang. Plate stores the width
        // of a horizontal slice, so remove it exactly once.
        let panel = |cx: f32, cy: f32, width: f32, height: f32| {
            let w = width - slant(height);
            Plate::new(
                origin.x + (cx - w * 0.5) * unit,
                origin.y + (cy - height * 0.5) * unit,
                w * unit,
                height * unit,
            )
        };
        Self {
            art: panel(-357., -1., 1000., 624.),
            score: panel(480.8, -156.5, 782., 313.),
            summary: panel(412.28, 99.5, 728., 112.),
            counts: panel(370.52, 255., 728., 112.),
            unit,
            controls,
        }
    }

    fn rating_center(self) -> Vec2 {
        vec2(self.score.cx() + 210.9 * self.unit, self.score.y + 153.6 * self.unit)
    }

    fn rating_hit(self, p: Vec2) -> bool {
        let d = (p - self.rating_center()).abs();
        d.x <= 110. * self.unit && d.y <= 116.4 * self.unit
    }
}

// Only darken the border. Stacking nested filled plates would also darken
// their interiors, making the half-transparent black panels nearly opaque.
fn frame(p: Plate, spread: f32) {
    let mut vertices = Vec::with_capacity(28);
    let mut indices = Vec::with_capacity(144);
    for (i, (distance, opacity)) in [
        (-1., 0.), (-0.55, 0.026), (-0.22, 0.11), (0., 0.19),
        (0.22, 0.11), (0.55, 0.026), (1., 0.),
    ].into_iter().enumerate() {
        let d = distance * spread;
        let y0 = p.y - d;
        let y1 = p.y + p.h + d;
        let x0 = p.left(y0) - d;
        let x1 = p.left(y1) - d;
        let w = p.w + d * 2.;
        for (x,y) in [(x0,y0), (x0+w,y0), (x1+w,y1), (x1,y1)] {
            vertices.push(Vertex::new(x,y,0.,0.,0.,fade(a(BLACK,opacity))));
        }
        if i > 0 {
            let start = (i as u16 - 1) * 4;
            for j in 0..4 {
                let v = start + j;
                let next = start + (j + 1) % 4;
                indices.extend([v, next, next + 4, v, next + 4, v + 4]);
            }
        }
    }
    draw_mesh(&Mesh { vertices, indices, texture: None });
}

fn cover_card(layout: Layout, song: &data::Song, diff: usize, mirror: bool, branch: Option<usize>) {
    let p = layout.art;
    let u = layout.unit;
    let left = p.cx() - 500. * u;
    let end = p.y + p.h;
    p.cover(song.art(diff), WHITE);
    // The bottom shade is clipped to the cover, including its slanted ends.
    p.row(end - 120.6 * u, 120.6 * u).shade(a(BLACK, 0.), a(BLACK, 0.68));
    if mirror {
        image("mirror", left + 128. * u, p.y, 214.5 * u, 136.5 * u, WHITE);
    }
    let c = &song.charts[diff];
    let level = c.name();
    let max_difficulty = 254. * u;
    let width = text_width(&level, 30. * u).min(max_difficulty);
    let end_x = left + 818.8 * u;
    let name_x = left + 54.7 * u;
    let max_title = (597.2 * u).min(end_x - width - name_x - 24. * u);
    trimmed(&song.title, name_x, end - 65. * u, 70. * u, max_title, WHITE);
    if let Some(letter) = branch.and_then(|i| data::RANDOM_LETTERS.get(i)) {
        let x = name_x + text_width(&song.title, 70. * u).min(max_title - 72. * u) + 16. * u;
        label(letter, x, end - 65. * u, 70. * u, a(WHITE, 0.53));
    }
    fit(&level, end_x - width, end - 42. * u, 30. * u, max_difficulty, WHITE);
}

fn history(stats: Stats, previous: Stats) -> Option<String> {
    if previous.score == 0 {
        return (stats.score > 0).then(|| "NEW BEST".into());
    }
    let delta = i64::from(stats.score) - i64::from(previous.score);
    Some(format!("Best   {:07}      {delta:+}", previous.score))
}

fn score_card(layout: Layout, stats: Stats, previous: Option<Stats>, t: f32) {
    let u = layout.unit;
    let p = layout.score;
    let left = p.cx() - 391. * u;
    let score = (stats.score as f32 * ease((t - 0.2) / 0.72)).round() as u32;
    let ink = a(WHITE, smooth((t - 0.19) / 0.22));
    // Keep the seven places fixed while the score counts up, even when the
    // player's chosen typeface has proportional numerals.
    for (i, n) in format!("{score:07}").chars().enumerate() {
        middle(n.encode_utf8(&mut [0;4]), left + (95. + i as f32 * 54.) * u,
               p.y + 204.4 * u, 80. * u, 54. * u, ink);
    }
    if let Some(line) = previous.and_then(|best| history(stats, best)) {
        fit(&line, left + 74.2 * u, p.y + 268. * u, 24. * u, 392. * u,
            a(WHITE, smooth((t - 0.66) / 0.28)));
    }
    let k = ((t - 0.57) / 0.34).clamp(0., 1.);
    if k > 0. {
        let scale = ease(k) + 0.075 * (std::f32::consts::PI * k).sin();
        let size = match grade(stats) { "F" => 156., "φ" => 204., _ => 192. };
        let pos = layout.rating_center();
        with_alpha(smooth(k * 3.), || rank(stats, pos.x, pos.y, size * u * scale));
    }
}

fn accuracy(value: f32) -> String {
    format!("{:05.2}%", value.clamp(0., 1.) * 100.)
}

fn breakdown(layout: Layout, stats: Stats, t: f32) {
    let u = layout.unit;
    let p = layout.summary;
    let x = p.cx() - 364. * u;
    let ink = a(WHITE, smooth((t - 0.29) / 0.27));
    let left = x + 60.8 * u;
    let right_x = x + 679. * u;
    fit(&stats.max_combo.to_string(), left, p.y + 43.2 * u, 50. * u, 280. * u, ink);
    right(&accuracy(stats.accuracy), right_x, p.y + 42.4 * u, 48. * u, ink);
    label("Max Combo", left, p.y + 77.6 * u, 24. * u, ink);
    right("Accuracy", right_x, p.y + 80. * u, 24. * u, ink);

    let p = layout.counts;
    let x = p.cx() - 364. * u;
    let ink = a(WHITE, smooth((t - 0.38) / 0.26));
    for (dx, key, value) in [
        (92.46, "Perfect", stats.perfect), (232.46, "Good", stats.good),
        (332.46, "Bad", stats.bad), (432.46, "Miss", stats.miss)
    ] {
        let col = x + dx * u;
        middle(&value.to_string(), col, p.y + 47. * u, 42. * u, 93. * u, ink);
        middle(key, col, p.y + 78. * u, 16. * u, 92. * u, ink);
    }
    for (dy, key, value) in [(45., "Early", stats.early), (71.6, "Late", stats.late)] {
        let y = p.y + dy * u;
        let digits = value.to_string();
        let w = text_width(&digits, 24. * u).min(87. * u);
        fit(key, x + 520.6 * u, y + if key == "Early" {1.5 * u} else {0.}, 24. * u, 66. * u, ink);
        fit(&digits, x + 675.7 * u - w, y, 24. * u, 87. * u, ink);
    }
}

fn action_corner(b: Rect, u: f32, t: f32, retry: bool) -> bool {
    let travel = (1. - ease((t - 0.14) / 0.4)) * 205. * u;
    let (p, icon_x, name, size) = if retry {
        (Plate::top(b.x - 36. * u - travel, b.y + 10. * u, 211. * u, 112. * u),
         b.x + 70. * u - travel, "retry", 48.)
    } else {
        (Plate::top(b.right() - 145. * u + travel, b.bottom() - 122. * u, 197. * u, 112. * u),
         b.right() - 70. * u + travel, "backInResault", 41.)
    };
    frame(p, 15. * u);
    p.fill(if p.hover() {color_u8!(26,26,26,255)} else {BLACK});
    p.col(if retry {p.w - 11. * u} else {0.}, 11. * u).fill(WHITE);
    icon(name, icon_x, p.cy(), size * u, WHITE);
    p.clicked()
}

impl App {
    pub(super) fn save_result(&mut self) {
        self.stage.save_failed = match self.try_save() {
            Ok(()) => false,
            Err(e) => { self.notice(format!("保存失败  {e}")); true }
        };
    }

    fn result_status(&mut self, b: Rect, u: f32) {
        let message = if self.stage.auto { "AUTOPLAY" }
            else if self.stage.event.is_some() || self.rehearsal.is_some() { "VISION REPLAY" }
            else if self.stage.tutorial { "Introduction" }
            else if self.stage.save_failed { "保存失败 · 重试" }
            else if self.temporary { "本地模式" }
            else { "已保存" };
        let w = (text_width(message, 24. * u) + 79. * u).max(172. * u);
        let tag = Plate::new(b.center().x - w * 0.5, b.y + 50. * u, w, 40. * u);
        tag.fill(a(BLACK, if tag.hover() {0.65} else {0.4}));
        tag.caption(message, 24. * u, WHITE);
        if tag.clicked() {
            if self.stage.save_failed {
                // Re-write the profile without counting this play twice.
                self.save_result();
            } else {
                self.stage.detail = !self.stage.detail;
            }
        }
        // The collection strip is normally hidden. Keep the shortcut available
        // from the status tag and the same C key as the chapter screen.
        let open = self.stage.detail && {
            let panel = Plate::new(b.center().x - 298.75 * u, b.bottom() - 122. * u, 597.5 * u, 84. * u);
            panel.fill(a(BLACK, if panel.hover(){0.7}else{0.5}));
            for x in [0., panel.w - 7.5 * u] { panel.col(x, 7.5 * u).fill(WHITE); }
            panel.caption("收集品", 34. * u, WHITE);
            panel.clicked()
        };
        if open || key(KeyCode::C) {
            self.sound("openSaturnOS");
            self.go(SaturnBoot);
        }
    }

    pub fn results(&mut self) {
        let (i, d) = self.stage.current;
        let s = self.stage.room_song.as_ref().unwrap_or(&self.db.songs[i]);
        let stats = self.stage.results.last().copied().unwrap_or_default();
        let t = self.page_time;
        let b = bounds();
        let layout = Layout::at(b, t);
        bg(&format!("~{}", s.backdrop(d)), 0.50);
        for p in [layout.art, layout.score, layout.summary, layout.counts] {
            frame(p, 20. * layout.unit);
        }
        for p in [layout.score, layout.summary, layout.counts] {
            p.fill(a(BLACK, 128. / 255.));
        }
        cover_card(layout, s, d, self.cfg.mirror && !self.stage.tutorial, self.stage.branch);
        let ranked = !self.stage.auto && !self.stage.tutorial && self.stage.event.is_none() && self.rehearsal.is_none() && self.stage.room_song.is_none();
        score_card(layout, stats, ranked.then_some(self.stage.best), t);
        breakdown(layout, stats, t);
        let u = layout.controls;
        if self.stage.online {
            if action_corner(b,u,t,false)||escape()||key(KeyCode::Enter){
                self.sound("Tap1");
                self.go(Online);
            }
            return;
        }
        if action_corner(b, u, t, true) || key(KeyCode::R) {
            self.sound("Tap2");
            self.retry();
            return;
        }
        if action_corner(b, u, t, false) || escape() || key(KeyCode::Enter) {
            self.sound("Tap1");
            self.leave_stage();
            return;
        }
        if self.profile_scaled(u) { self.toggle_player_id(); }
        self.result_status(b, u);
        if t >= 0.91 && activated(|v| layout.rating_hit(v)) {
            screenshot("result");
            self.notice("已保存到 preview/result.png");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_plates_and_grade_hit_area() {
        let l = Layout::at(Rect::new(0.,0.,1920.,1080.), 1.5);
        for (p, x, top, end) in [
            (l.art, 270.2, 227., 851.), (l.score, 1133.7, 227., 540.),
            (l.summary, 1038.3, 583.5, 695.5), (l.counts, 996.5, 739., 851.),
        ] {
            assert!((p.left(p.y) - x).abs() < 0.1);
            assert!((p.y-top).abs() < 0.1 && (p.y+p.h-end).abs()<0.1);
        }
        assert!(l.rating_hit(vec2(1652.,380.)));
        assert!(!l.rating_hit(vec2(1487.,430.)));
    }

    #[test]
    fn frame_edges_stay_visible_and_parallel() {
        for (w,h) in [(1920.,1080.),(1280.,958.),(1024.,768.),(2340.,1080.),(2560.,1080.),(900.,900.)] {
            let l = Layout::at(Rect::new(0.,0.,w,h), 2.);
            for p in [l.score,l.summary,l.counts] {
                let gap = p.left(p.y)-l.art.left(p.y)-l.art.w;
                assert!((29.9..31.).contains(&(gap/l.unit)));
                assert!(p.left(p.y)+p.w<=w);
            }
            assert!(l.art.left(l.art.y+l.art.h)>0.);
            assert!(l.art.y>135.*l.controls);
            assert!(l.counts.y+l.counts.h<h-122.*l.controls);
        }
    }

    #[test]
    fn score_labels_handle_zero_full_accuracy_and_deltas() {
        assert_eq!(accuracy(0.),"00.00%");
        assert_eq!(accuracy(1.),"100.00%");
        let empty=Stats::default();
        assert!(history(empty,empty).is_none());
        let best=Stats{score:940_000,..empty};
        assert_eq!(history(best,empty).as_deref(),Some("NEW BEST"));
        assert!(history(empty,best).unwrap().ends_with("-940000"));
    }
}
