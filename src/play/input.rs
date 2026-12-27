use super::{Kind, Note, State, chart::Pose};
use crate::ui::point;
use macroquad::prelude::*;
use std::collections::{HashMap,HashSet};

pub(super) const PERFECT: f32 = 0.080;
pub(super) const GOOD: f32 = 0.160;
pub(super) const BAD: f32 = 0.200;
const RADIUS: f32 = 1600. * 0.118125 * 2.;

/// Distance along the judge line's lane. On tall windows the pose axis is
/// stretched to fill the viewport, so use its direction for hit testing.
fn lane_distance(position: Vec2, target: Vec2, axis: Vec2) -> f32 {
    (position - target).dot(axis.normalize_or_zero()).abs()
}

/// Macroquad keeps only the latest phase per touch. A tap that begins and
/// moves before the game frame arrives as `Moved`, not `Started`, so the
/// first observed Moved of a new touch has to count as a press. Drag/Flick
/// did not depend on this press flag, which made only Tap/Hold look dropped.
fn first_contact_presses(phase: TouchPhase, was_active: bool) -> bool {
    match phase {
        TouchPhase::Started => true,
        TouchPhase::Moved => !was_active,
        _ => false,
    }
}

#[derive(Default)]
pub(super) struct Inputs {
    previous: HashMap<u64, (Vec2, f32)>,
    active: HashSet<u64>,
}

#[derive(Default)]
pub(super) struct Contact {
    pub id: u64,
    // Keyboard presses are time-based. Pointer hits are projected onto the
    // moving line, so the user can press anywhere along the note's approach.
    pub position: Option<Vec2>,
    pub pressed: bool,
    pub flick: bool,
    pub holding: bool,
}

impl Contact {
    pub fn distance(&self, note: &Note, pose: Pose) -> f32 {
        self.position
            .map(|p| lane_distance(p, pose.target(note.x), pose.axis))
            .unwrap_or(0.)
    }

    pub fn reaches(&self, note: &Note, pose: Pose) -> bool {
        self.distance(note, pose) <= RADIUS
    }

    pub fn candidate(&self, notes: &[Note], poses: &[Pose], now: f32) -> Option<usize> {
        let mut best = None;
        let mut weight = f32::INFINITY;
        for (i, note) in notes.iter().enumerate() {
            let early = note.time - now;
            if !matches!(note.state, State::Waiting) || early < -GOOD {
                continue;
            }
            let can_hit = match note.kind {
                Kind::Drag => false,
                Kind::Flick => self.flick && early <= GOOD,
                Kind::Tap => self.pressed && early <= BAD,
                Kind::Hold => self.pressed && early <= GOOD,
            };
            if !can_hit {
                continue;
            }
            let distance = self.distance(note, poses[note.line]);
            let w = early.abs() + 0.060 * distance / RADIUS;
            if distance <= RADIUS && w < weight {
                weight = w;
                best = Some(i);
            }
        }
        best
    }
}

impl Inputs {
    pub fn poll(&mut self, time: f32) -> Vec<Contact> {
        let mut contacts = Vec::new();
        let mut last = std::mem::take(&mut self.previous);
        let viewport=crate::ui::play_area::current().filter(|frame|frame.inset());
        let mut pointer = |id, position: Vec2, pressed:bool| {
            if viewport.is_some_and(|frame|!frame.canvas.contains(position)){return;}
            let flick = !pressed && last.remove(&id).is_some_and(|(p, t)| {
                let dt = (time - t).max(0.004);
                dt < 0.12 && position.distance(p) > (460. * dt).max(3.)
            });
            self.previous.insert(id, (position, time));
            contacts.push(Contact {
                id,
                position: Some(position),
                pressed,
                flick,
                holding: false,
            });
        };
        let touches = touches();
        if touches.is_empty() {
            self.active.clear();
            let (x, y) = mouse_position();
            for (id, button) in [(0, MouseButton::Left), (1, MouseButton::Right)] {
                let pressed = is_mouse_button_pressed(button);
                if pressed || is_mouse_button_down(button) {
                    pointer(id, point(x, y), pressed);
                }
            }
        } else {
            // Ignore macroquad's synthetic mouse while real contacts exist.
            let mut active = HashSet::new();
            for t in touches {
                if matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                    // A quick tap can start and end between two game frames.
                    // Macroquad only retains the final (Ended) phase in that
                    // case, so synthesize the press instead of losing the tap.
                    if t.phase == TouchPhase::Ended && !self.active.contains(&t.id) {
                        pointer(t.id, point(t.position.x, t.position.y), true);
                    }
                    continue;
                }
                // A new touch can start and move before the next game frame.
                // Macroquad stores only the latest phase per touch, so the
                // original Started may already have been overwritten by Moved.
                // The first observed phase must still count as a press.
                let was_active = self.active.contains(&t.id);
                active.insert(t.id);
                pointer(t.id, point(t.position.x, t.position.y),
                    first_contact_presses(t.phase, was_active));
            }
            self.active = active;
        }
        use KeyCode::*;
        for key in [A, S, D, F, J, K, L] {
            let pressed = is_key_pressed(key);
            if pressed || is_key_down(key) {
                contacts.push(Contact {
                    pressed,
                    flick: pressed,
                    ..Default::default()
                });
            }
        }
        contacts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lane_distance_ignores_stretched_axis_length() {
        let target = vec2(800., 450.);
        let vertical = vec2(0., 4. / 3.);
        assert!((lane_distance(vec2(800., 460.), target, vertical) - 10.).abs() < 1e-4);
        let rotated = vec2(1., 4. / 3.);
        let point = target + rotated.normalize() * 10.;
        assert!((lane_distance(point, target, rotated) - 10.).abs() < 1e-4);
    }

    #[test]
    fn first_observed_move_still_counts_as_press() {
        assert!(first_contact_presses(TouchPhase::Started, false));
        assert!(first_contact_presses(TouchPhase::Moved, false));
        assert!(!first_contact_presses(TouchPhase::Moved, true));
        assert!(!first_contact_presses(TouchPhase::Stationary, false));
        assert!(!first_contact_presses(TouchPhase::Ended, false));
    }
}

