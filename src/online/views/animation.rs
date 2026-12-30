//! Shared motion for the room overlays. The server clock never waits for a tween.
use super::*;

const OPEN_TIME: f32 = 0.26;
const CLOSE_TIME: f32 = 0.18;
const START_SCALE: f32 = 0.78;

#[derive(Default)]
pub(in crate::app::online) struct Popup {
    active: Panel,
    progress: f32,
    exit: Option<Box<Do>>,
}

impl Popup {
    pub(super) fn advance(&mut self, panel: Panel, dt: f32) {
        if panel == Panel::None {
            if self.active != Panel::None {
                *self = Self::default();
            }
            return;
        }
        if self.active != panel {
            *self = Self {
                active: panel,
                ..Self::default()
            };
        }
        let rate = if self.exit.is_some() {
            -1. / CLOSE_TIME
        } else {
            1. / OPEN_TIME
        };
        self.progress = (self.progress + dt.clamp(0., 0.05) * rate).clamp(0., 1.);
    }
    fn pose(&self) -> (f32, f32) {
        let t = self.progress;
        // Keep most of the scale travel visible. A fast fade combined with
        // a gentle deceleration avoids a translucent flash at full size.
        let travel = 0.65 * smooth(t) + 0.35 * ease(t);
        (START_SCALE + (1. - START_SCALE) * travel, smooth(t * 1.75))
    }
    pub(super) fn show(&mut self, panel: Panel) {
        *self = Self {
            active: panel,
            progress: 1.,
            exit: None,
        };
    }
    #[cfg(any(test, target_os = "windows", target_os = "macos", target_os = "linux"))]
    pub(in crate::app::online) fn settled(&self) -> bool {
        self.active != Panel::None && self.exit.is_none() && self.progress >= 1.
    }
}

const PERIOD: f32 = 1.05;
fn mark(i: usize, time: f32, x: f32, y: f32, k: f32) -> (Plate, f32) {
    let t = (time - 0.135 * i as f32).rem_euclid(PERIOD) / 0.515;
    let pulse = (std::f32::consts::PI * t.min(1.)).sin().powi(2);
    let shape = Plate::new(
        x + ((i as f32 - 1.) * 27. - 10.) * k,
        y - (9. + 4.5 * pulse) * k,
        20. * k,
        18. * k,
    );
    (shape, 0.27 + 0.73 * pulse)
}

pub(super) fn loading(x: f32, y: f32, k: f32, tint: Color, time: f32) {
    for i in 0..3 {
        let (shape, opacity) = mark(i, time, x, y, k);
        shape.fill(a(tint, opacity));
    }
}

impl App {
    pub(super) fn online_panels(&mut self) {
        let s = &mut self.multi.session;
        let closing = s.popup.exit.is_some();
        if closing {
            cancel_pointer();
            if s.popup.progress <= 0. {
                let next = *s.popup.exit.take().unwrap();
                s.panel = Panel::None;
                s.popup = Popup::default();
                self.run_do(next);
                return;
            }
        }
        let (scale, alpha) = s.popup.pose();
        full_rect(a(BLACK, 0.61 * smooth(s.popup.progress * 1.25)));
        let command = panel_zoom(scale, || with_alpha(alpha, || self.panel_content()));
        if !closing && let Some(next) = command {
            // Changing how the room works should not dismiss the settings sheet.
            if self.multi.session.panel == Panel::Control && !matches!(next, Do::Open(_)) {
                self.run_do(next);
            } else {
                self.multi.session.popup.exit = Some(Box::new(next));
            }
            cancel_pointer();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn popup_reverses_from_its_current_pose_and_drops_stale_commands() {
        let mut p = Popup::default();
        let mut prev = p.pose();
        assert_eq!(prev, (START_SCALE, 0.));
        for _ in 0..30 {
            p.advance(Panel::Chat, 0.01);
            let pose = p.pose();
            assert!(pose.0 >= prev.0 && pose.1 >= prev.1);
            prev = pose;
        }
        assert!(p.settled());
        assert_eq!(prev, (1., 1.));
        p.exit = Some(Box::new(Do::Leave));
        for _ in 0..20 {
            p.advance(Panel::Chat, 0.01);
            let pose = p.pose();
            assert!(pose.0 <= prev.0 && pose.1 <= prev.1);
            prev = pose;
        }
        assert_eq!(prev, (START_SCALE, 0.));
        p.advance(Panel::Share, 0.05);
        assert!(p.exit.is_none());
        let initial = p.pose();
        p.exit = Some(Box::new(Do::DiscardOffer));
        assert_eq!(p.pose(), initial);
        p.advance(Panel::Share, 0.01);
        assert!(p.pose().0 < initial.0);
    }
    #[test]
    fn three_marks_follow_in_order_and_keep_the_selector_slant() {
        for i in 0..3 {
            let peak = 0.515 * 0.5 + 0.135 * i as f32;
            let (p, opacity) = mark(i, peak, 100., 50., 1.52);
            assert!((opacity - 1.).abs() < 1e-5);
            assert!(
                ((p.left(p.y) - p.left(p.y + p.h)) / p.h - 15f32.to_radians().tan()).abs() < 1e-5
            );
            let (again, alpha) = mark(i, peak + PERIOD, 100., 50., 1.52);
            assert!((alpha - opacity).abs() < 1e-5 && (p.y - again.y).abs() < 1e-4);
            assert!(opacity > mark((i + 1) % 3, peak, 100., 50., 1.52).1);
        }
    }
}
