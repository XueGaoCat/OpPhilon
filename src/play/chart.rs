//! Chart decoding. Three families are accepted:
//! - the Phigros/PEC-style export inside the APK (`formatVersion` 1 or 3),
//! - Re:PhiEdit (RPE) JSON, as documented by phira-docs.
//! - PhiEdit text charts in community packages.
//! Everything is converted to seconds and screen pixels at load time so the
//! rest of the engine only deals with one representation.
use super::{Kind, Note, State};
use macroquad::prelude::*;
use serde::Deserialize;
mod pec;
mod visual;
use visual::{Extended, Visuals, Controls};

/// RPE charts are authored in a 1350 x 900 space; notes and lines are scaled
/// to the 1600 x 900 playfield.
const RPE_WIDTH: f32 = 1350.;
const RPE_HEIGHT: f32 = 900.;
// The paired ENERGY SYNERGY MATRIX Legacy files encode 1.0 native
// speed as 4.5 in RPE. The two formats also use opposite rotation signs.
const RPE_SPEED:f32=4.5;

// ---------------------------------------------------------------------------
// Phigros / PEC-style JSON
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PeChart {
    format_version: u8,
    #[serde(default)]
    offset: f32,
    judge_line_list: Vec<PeLine>,
    #[serde(default, rename="blockAreaList", alias="BlockAreaList")]
    areas: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PeLine {
    bpm: f64,
    #[serde(default)]
    notes_above: Vec<PeNote>,
    #[serde(default)]
    notes_below: Vec<PeNote>,
    #[serde(default)]
    speed_events: Vec<PeSpeed>,
    #[serde(default)]
    judge_line_move_events: Vec<PeEvent>,
    #[serde(default)]
    judge_line_rotate_events: Vec<PeEvent>,
    #[serde(default)]
    judge_line_disappear_events: Vec<PeEvent>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PeNote {
    #[serde(rename = "type")]
    kind: u8,
    time: f64,
    position_x: f32,
    #[serde(default)]
    hold_time: f64,
    speed: f32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PeSpeed {
    start_time: f64,
    end_time: f64,
    value: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PeEvent {
    start_time: f32,
    end_time: f32,
    start: f32,
    end: f32,
    #[serde(default)]
    start2: f32,
    #[serde(default)]
    end2: f32,
}

// ---------------------------------------------------------------------------
// Re:PhiEdit (RPE) JSON
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RpeChart {
    #[serde(rename = "META", default)]
    meta: RpeMeta,
    #[serde(rename = "BPMList", default)]
    bpm_list: Vec<RpeBpm>,
    #[serde(rename = "judgeLineList", default)]
    judge_line_list: Vec<RpeLine>,
    /// Official BlockAreaList and rpe-next noise areas share this key but
    /// have different schemas; keep the raw entries until the format is known.
    #[serde(default, alias = "BlockAreaList")]
    block_area_list: Option<Vec<serde_json::Value>>,
    #[serde(default)]
    noise_area_options: RpeNoiseOptions,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RpeNoiseOptions {
    #[serde(default)]
    ignore_triple_inversion: bool,
}

#[derive(Deserialize, Default)]
struct RpeMeta {
    /// Milliseconds added to a beat's timestamp on the audio clock.
    #[serde(default)]
    offset: f64,
    #[serde(default,rename="RPEVersion")]
    version:serde_json::Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RpeBpm {
    bpm: f64,
    #[serde(default = "zero_beat")]
    start_time: [f64; 3],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RpeLine {
    #[serde(default)]
    event_layers: Option<Vec<Option<RpeLayer>>>,
    #[serde(default)]
    notes: Option<Vec<RpeNote>>,
    #[serde(default = "minus_one")]
    father: i32,
    #[serde(default,deserialize_with="bool_flag")]
    rotate_with_father: bool,
    #[serde(rename = "bpmfactor", default = "one_f64")]
    bpm_factor: f64,
    #[serde(default="one_i32",deserialize_with="int_flag")]
    is_cover: i32,
    #[serde(default)]
    z_order: i32,
    #[serde(rename="attachUI")]
    attach_ui: Option<String>,
    extended: Option<Extended>,
    #[serde(flatten)]
    controls: Controls,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RpeLayer {
    #[serde(default)]
    move_x_events: Option<Vec<RpeEvent>>,
    #[serde(default)]
    move_y_events: Option<Vec<RpeEvent>>,
    #[serde(default)]
    rotate_events: Option<Vec<RpeEvent>>,
    #[serde(default)]
    alpha_events: Option<Vec<RpeEvent>>,
    #[serde(default)]
    speed_events: Option<Vec<RpeEvent>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RpeEvent<T=f32> {
    #[serde(default = "one_i32")]
    easing_type: i32,
    #[serde(default)]
    easing_left: f32,
    #[serde(default = "one_f32")]
    easing_right: f32,
    #[serde(default,deserialize_with="int_flag")]
    bezier: i32,
    #[serde(default)]
    bezier_points: [f32; 4],
    start: T,
    end: T,
    #[serde(default = "zero_beat")]
    start_time: [f64; 3],
    #[serde(default = "zero_beat")]
    end_time: [f64; 3],
}

impl<T> RpeEvent<T>{
    fn curve(&self)->Ease{
        let (l,r)=if self.easing_type<=1 || self.bezier!=0{(0.,1.)}else{(self.easing_left,self.easing_right)};
        Ease::new(self.easing_type,l,r,&self.bezier_points,self.bezier!=0)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RpeNote {
    #[serde(rename = "type", default = "one_i32")]
    kind: i32,
    #[serde(default = "zero_beat")]
    start_time: [f64; 3],
    #[serde(default)]
    end_time: Option<[f64; 3]>,
    #[serde(default)]
    position_x: f32,
    #[serde(default = "one_i32",deserialize_with="int_flag")]
    above: i32,
    #[serde(default = "one_f32")]
    speed: f32,
    #[serde(default,deserialize_with="int_flag")]
    is_fake: i32,
    #[serde(default="one_f32")]
    size:f32,
    #[serde(default)]
    alpha:Option<f32>,
    #[serde(default)]
    visible_time:Option<f32>,
    #[serde(default)]
    y_offset:f32,
    tint: Option<[u8;3]>,
}
fn int_flag<'de,D:serde::Deserializer<'de>>(d:D)->Result<i32,D::Error>{
    let v=serde_json::Value::deserialize(d)?;
    Ok(v.as_f64().map(|x|x as i32).unwrap_or_else(||i32::from(v.as_bool().unwrap_or_default())))
}
fn bool_flag<'de,D:serde::Deserializer<'de>>(d:D)->Result<bool,D::Error>{Ok(int_flag(d)?!=0)}

fn one_f32() -> f32 { 1. }
fn one_f64() -> f64 { 1. }
fn one_i32() -> i32 { 1 }
fn minus_one() -> i32 { -1 }
fn zero_beat() -> [f64; 3] { [0., 0., 1.] }

// ---------------------------------------------------------------------------
// Shared representation
// ---------------------------------------------------------------------------

/// Piecewise event; times are seconds, values are already in engine units.
#[derive(Clone, Copy)]
struct Event {
    start_time: f32,
    end_time: f32,
    a: f32,
    b: f32,
    ease: Ease,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Ease {
    kind: u8,
    left: f32,
    right: f32,
    bezier: [f32; 4],
    has_bezier: bool,
}

impl Ease {
    const LINEAR: Ease = Ease {
        kind: 1,
        left: 0.,
        right: 1.,
        bezier: [0.; 4],
        has_bezier: false,
    };

    pub(super) fn new(kind: i32, left: f32, right: f32, bezier: &[f32; 4], has_bezier: bool) -> Self {
        let left = left.clamp(0., 1.);
        let right = right.clamp(0., 1.);
        Self {
            kind: if (1..=29).contains(&kind){kind as u8}else{1},
            left: if left <= right { left } else { 0. },
            right: if left <= right { right } else { 1. },
            bezier: *bezier,
            has_bezier,
        }
    }

    /// Map a normalized time 0..=1 through the easing window and function.
    pub(super) fn apply(self, u: f32) -> f32 {
        let u = u.clamp(0., 1.);
        if self.kind>1 && !self.has_bezier && (self.left>0. || self.right<1.) {
            // RPE selects a sub-curve and normalizes both endpoints.
            let a=ease_kind(self.kind,self.left);
            let b=ease_kind(self.kind,self.right);
            if (b-a).abs()<1e-7{return u;}
            let x=self.left+(self.right-self.left)*u;
            return (ease_kind(self.kind,x)-a)/(b-a);
        }
        let w = if self.left > 0. || self.right < 1. {
            if self.right > self.left {
                ((u - self.left) / (self.right - self.left)).clamp(0., 1.)
            } else {
                u
            }
        } else {
            u
        };
        if self.has_bezier {
            bezier_y(&self.bezier, w)
        } else {
            ease_kind(self.kind, w)
        }
    }
}

/// RPE easing table (1..=29). Unknown values fall back to linear.
fn ease_kind(kind: u8, t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    match kind {
        2 => (t * std::f32::consts::FRAC_PI_2).sin(),
        3 => 1. - (t * std::f32::consts::FRAC_PI_2).cos(),
        4 => 1. - (1. - t) * (1. - t),
        5 => t * t,
        6 => (1. - (std::f32::consts::PI * t).cos()) / 2.,
        7 => if t < 0.5 { 2. * t * t } else { 1. - (-2. * t + 2.).powi(2) / 2. },
        8 => 1. - (1. - t).powi(3),
        9 => t.powi(3),
        10 => 1. - (1. - t).powi(4),
        11 => t.powi(4),
        12 => if t < 0.5 { 4. * t.powi(3) } else { 1. - (-2. * t + 2.).powi(3) / 2. },
        13 => if t < 0.5 { 8. * t.powi(4) } else { 1. - (-2. * t + 2.).powi(4) / 2. },
        14 => 1. - (1. - t).powi(5),
        15 => t.powi(5),
        16 => if t >= 1. { 1. } else { 1. - 2f32.powf(-10. * t) },
        17 => if t <= 0. { 0. } else { 2f32.powf(10. * t - 10.) },
        18 => (1. - (t - 1.).powi(2)).max(0.).sqrt(),
        19 => 1. - (1. - t * t).max(0.).sqrt(),
        20 => 1. + 2.70158 * (t - 1.).powi(3) + 1.70158 * (t - 1.).powi(2),
        21 => 2.70158 * t.powi(3) - 1.70158 * t * t,
        22 => if t < 0.5 {
            (1. - (1. - (2. * t).powi(2)).max(0.).sqrt()) / 2.
        } else {
            ((1. - (-2. * t + 2.).powi(2)).max(0.).sqrt() + 1.) / 2.
        },
        23 => {
            if t < 0.5 {
                ((2. * t).powi(2) * ((2.5949095 + 1.) * 2. * t - 2.5949095)) / 2.
            } else {
                let s = 2. * t - 2.;
                (s * s * ((2.5949095 + 1.) * s + 2.5949095) + 2.) / 2.
            }
        }
        24 => if t <= 0. { 0. } else if t >= 1. { 1. } else {
            2f32.powf(-10. * t) * ((t * 10. - 0.75) * (2. * std::f32::consts::PI / 3.)).sin() + 1.
        },
        25 => if t <= 0. { 0. } else if t >= 1. { 1. } else {
            -2f32.powf(10. * t - 10.) * ((t * 10. - 10.75) * (2. * std::f32::consts::PI / 3.)).sin()
        },
        26 => out_bounce(t),
        27 => 1. - out_bounce(1. - t),
        28 => if t < 0.5 {
            (1. - out_bounce(1. - 2. * t)) / 2.
        } else {
            (1. + out_bounce(2. * t - 1.)) / 2.
        },
        29 => if t <= 0. { 0. } else if t >= 1. { 1. } else {
            let s = ((20. * t - 11.125) * (2. * std::f32::consts::PI / 4.5)).sin();
            if t < 0.5 {
                -2f32.powf(20. * t - 10.) * s / 2.
            } else {
                2f32.powf(-20. * t + 10.) * s / 2. + 1.
            }
        },
        _ => t,
    }
}

fn out_bounce(t: f32) -> f32 {
    const N: f32 = 7.5625;
    const D: f32 = 2.75;
    if t < 1. / D {
        N * t * t
    } else if t < 2. / D {
        let s = t - 1.5 / D;
        N * s * s + 0.75
    } else if t < 2.5 / D {
        let s = t - 2.25 / D;
        N * s * s + 0.9375
    } else {
        let s = t - 2.625 / D;
        N * s * s + 0.984375
    }
}

/// Cubic bezier from (0,0) to (1,1) with the two RPE control points; returns y(x).
fn bezier_y(points: &[f32; 4], x: f32) -> f32 {
    let (x1, y1) = (points[0].clamp(0., 1.), points[1]);
    let (x2, y2) = (points[2].clamp(0., 1.), points[3]);
    let mut lo = 0.;
    let mut hi = 1.;
    for _ in 0..24 {
        let s = (lo + hi) * 0.5;
        let om = 1. - s;
        let px = 3. * om * om * s * x1 + 3. * om * s * s * x2 + s * s * s;
        if px < x { lo = s; } else { hi = s; }
    }
    let s = (lo + hi) * 0.5;
    let om = 1. - s;
    3. * om * om * s * y1 + 3. * om * s * s * y2 + s * s * s
}

struct Layer {
    x: Vec<Event>,
    y: Vec<Event>,
    rot: Vec<Event>,
    alpha: Vec<Event>,
    alpha_default: f32,
}

impl Default for Layer {
    fn default() -> Self {
        Self { x: Vec::new(), y: Vec::new(), rot: Vec::new(), alpha: Vec::new(), alpha_default: 0. }
    }
}

struct Speed {
    start: f32,
    end: f32,
    a: f32,
    b: f32,
    floor: f64,
}

pub(super) struct Line {
    layers: Vec<Layer>,
    speed: Vec<Vec<Speed>>,
    father: i32,
    rotate_with_father: bool,
    /// RPE events take their default value before the first event; the older
    /// export clamps to the first event's start value.
    zero_before: bool,
    pub order:(i32,usize),
    pub ui:Option<String>,
    pub visuals: Visuals,
    cover: bool,
    pec_clock: Option<std::sync::Arc<[(f64,f64)]>>,
}

#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub origin: Vec2,
    pub axis: Vec2,
    /// Scroll direction for notes. It stays perpendicular to the scaled
    /// `axis`, but its length is the original normal transformed by the same
    /// aspect-ratio scale, so tall-screen flow speed stays correct without
    /// moving rotated notes diagonally relative to their sprites.
    pub normal: Vec2,
    pub angle: f32,
    pub alpha: f32,
    pub floor: f64,
    pub hidden: bool,
    pub cover: bool,
    pub visible_until:f32,
    pub scroll:f32,
}

impl Pose {
    pub fn target(self, x: f32) -> Vec2 {
        self.origin + self.axis * x
    }
}

fn sample(events: &[Event], t: f32, fallback: f32, zero_before: bool) -> f32 {
    if events.is_empty() {
        return fallback;
    }
    let i = events.partition_point(|e| e.start_time <= t);
    if i == 0 {
        return if zero_before { fallback } else { events[0].a };
    }
    let e = &events[i - 1];
    let u = if e.end_time <= e.start_time {
        (t >= e.start_time) as u8 as f32
    } else {
        (t - e.start_time) / (e.end_time - e.start_time)
    };
    e.a + (e.b - e.a) * e.ease.apply(u)
}

fn unpack_v1(packed: f32) -> (f32, f32) {
    ((packed / 1000.).floor() / 880., packed.rem_euclid(1000.) / 520.)
}

fn finish_speed(mut events: Vec<Speed>) -> Vec<Speed> {
    events.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut floor = 0.;
    for s in &mut events {
        if s.end < s.start {
            s.end = s.start;
        }
        s.floor = floor;
        floor += f64::from(s.end - s.start) * (f64::from(s.a) + f64::from(s.b)) / 2.;
    }
    events
}

fn rpe_speed(mut events: Vec<Speed>)->Vec<Speed>{
    events.sort_by(|a,b|a.start.total_cmp(&b.start));
    let mut continuous=Vec::with_capacity(events.len());
    // Some 100-series exports have reversed or truncated end beats. A
    // constant speed lasts until the next key, even across a malformed gap.
    for (i,s) in events.iter().enumerate(){
        let next=events.get(i+1).map(|n|n.start);
        let mut end=s.end.max(s.start);
        if let Some(until)=next{
            end=if s.a==s.b||end<=s.start{until}else{end.min(until)};
        }
        let b=if s.end>s.start && end<s.end {
            s.a+(s.b-s.a)*(end-s.start)/(s.end-s.start)
        }else{s.b};
        continuous.push(Speed{start:s.start,end,a:s.a,b,floor:0.});
        if let Some(until)=next && until>end {
            continuous.push(Speed{start:end,end:until,a:b,b,floor:0.});
        }
    }
    finish_speed(continuous)
}

// Level 12, JudgeLine sprite: 1920 × 3 px at 100 pixels/unit, transform
// (3, 2.5), orthographic camera half-height 5. The line is 5.76 screens
// long. A tall viewport has already scaled the pose axis for note positions;
// use just its direction here to avoid stretching a second time on rotation.
fn official_stroke(axis: Vec2, height: f32) -> (Vec2, f32) {
    let px = height / (2. * 5. * 100.);
    (axis.normalize_or_zero() * (1920. * 3. * 0.5 * px), 3. * 2.5 * px)
}

impl Line {
    pub fn native(&self)->bool{ !self.zero_before }

    pub fn stroke(&self,community:bool,axis:Vec2,height:f32)->(Vec2,f32){
        if self.native() && !community {return official_stroke(axis,height);}
        let half=if self.pec_clock.is_some(){800.*3.91}
        else if self.zero_before{800.*4000./RPE_WIDTH}
        else{450.*5.75};
        (axis*half,if !community{6.}else if self.native(){6.75}else{8.})
    }

    pub fn father(&self) -> i32 {
        self.father
    }

    fn floor_at(&self, t: f32) -> f64 {
        if self.speed.is_empty() {
            // No speed events: floor advances one unit per second.
            return f64::from(t);
        }
        self.speed.iter().map(|events|Self::layer_floor(events,t,self.zero_before)).sum()
    }
    fn layer_floor(speed:&[Speed],t:f32,continue_last:bool)->f64{
        let i = speed.partition_point(|s| s.start <= t);
        if i == 0 {
            return if continue_last{0.}else{f64::from(t)};
        }
        let s = &speed[i - 1];
        let dt = f64::from(t.min(s.end))-f64::from(s.start);
        let dur = f64::from(s.end)-f64::from(s.start);
        let u = if dur > 0. { dt / dur } else { 1. };
        let value = f64::from(s.a) + f64::from(s.b - s.a) * u;
        let ramp=dt * (f64::from(s.a) + value) / 2.;
        // An RPE endTime finishes the interpolation, not the scrolling.
        // Christmas SP has one speed event ending at beat 1. Sustain its
        // terminal value until another key, including an explicit zero.
        let tail=if continue_last && t>s.end{
            (f64::from(t)-f64::from(s.end))*f64::from(s.b)
        }else{0.};
        s.floor + ramp + tail
    }

    /// Pose at `seconds` on the song clock. `parent` is the father line pose.
    pub fn at(&self, seconds: f32, parent: Option<Pose>) -> Pose {
        let mut offset = Vec2::ZERO;
        let mut rotation = 0.;
        let mut alpha = 0.;
        for layer in &self.layers {
            offset.x += sample(&layer.x, seconds, 0., self.zero_before);
            offset.y += sample(&layer.y, seconds, 0., self.zero_before);
            rotation += sample(&layer.rot, seconds, 0., self.zero_before);
            alpha += sample(&layer.alpha, seconds, layer.alpha_default, self.zero_before);
        }
        if let Some(p) = parent {
            // Local coordinates always orbit the parent. rotateWithFather
            // separately determines whether the line's own axis follows it.
            offset = p.axis.rotate(offset) + p.origin - vec2(800., 450.);
            if self.rotate_with_father {
                rotation += -p.angle.to_degrees();
            }
        }
        let angle = -rotation.to_radians();
        let mut hidden = self.zero_before && alpha < 0.;
        let mut visible_until = f32::INFINITY;
        if let Some(clock)=&self.pec_clock && alpha<0. {
            let code=(-alpha).floor() as u32;
            hidden=code==1;
            if (100..1000).contains(&code) {
                visible_until=pec::horizon(clock,seconds,(code-100) as f64/10.);
            }
        }
        let axis=Vec2::from_angle(angle);
        Pose {
            origin: vec2(800., 450.) + offset,
            axis,
            normal: vec2(axis.y, -axis.x),
            angle,
            alpha: alpha.clamp(0., 1.),
            floor: self.floor_at(seconds),
            hidden,
            cover:self.cover,
            visible_until,
            scroll: if self.pec_clock.is_some(){450.*7./5.85}else{450./0.83175},
        }
    }
}

// ---------------------------------------------------------------------------
// Phigros / PEC decoding
// ---------------------------------------------------------------------------

fn decode_pe(chart: PeChart) -> Result<(Vec<Line>, Vec<Note>, f32), String> {
    if !matches!(chart.format_version, 1 | 3) {
        return Err(format!("不支持谱面版本 {}", chart.format_version));
    }
    let mut lines = Vec::with_capacity(chart.judge_line_list.len());
    let mut notes = Vec::new();
    for (index, raw) in chart.judge_line_list.into_iter().enumerate() {
        if raw.bpm <= 0. {
            return Err(format!("判定线 {index} 的 BPM 无效"));
        }
        let tick = 60. / (32. * raw.bpm);
        // Position: x is stored in `start`/`end`, y in `start2`/`end2`.
        let mut x = Vec::with_capacity(raw.judge_line_move_events.len());
        let mut y = Vec::with_capacity(raw.judge_line_move_events.len());
        for e in raw.judge_line_move_events {
            let st = (f64::from(e.start_time) * tick) as f32;
            let et = (f64::from(e.end_time) * tick) as f32;
            let (sx, sy, ex, ey) = if chart.format_version == 1 {
                let (sx, sy) = unpack_v1(e.start);
                let (ex, ey) = unpack_v1(e.end);
                (sx, sy, ex, ey)
            } else {
                (e.start, e.start2, e.end, e.end2)
            };
            x.push(Event {
                start_time: st,
                end_time: et,
                a: 1600. * sx - 800.,
                b: 1600. * ex - 800.,
                ease: Ease::LINEAR,
            });
            y.push(Event {
                start_time: st,
                end_time: et,
                // Screen y grows downwards: chart y=1 is the top edge.
                a: 450. - 900. * sy,
                b: 450. - 900. * ey,
                ease: Ease::LINEAR,
            });
        }
        x.sort_by(|a, b| a.start_time.total_cmp(&b.start_time));
        y.sort_by(|a, b| a.start_time.total_cmp(&b.start_time));
        let scalar = |list: Vec<PeEvent>| -> Vec<Event> {
            let mut out: Vec<Event> = list
                .into_iter()
                .map(|e| Event {
                    start_time: (f64::from(e.start_time) * tick) as f32,
                    end_time: (f64::from(e.end_time) * tick) as f32,
                    a: e.start,
                    b: e.end,
                    ease: Ease::LINEAR,
                })
                .collect();
            out.sort_by(|a, b| a.start_time.total_cmp(&b.start_time));
            out
        };
        let rot = scalar(raw.judge_line_rotate_events);
        let alpha = scalar(raw.judge_line_disappear_events);
        let speed = finish_speed(
            raw.speed_events
                .into_iter()
                .map(|s| Speed {
                    start: (s.start_time * tick) as f32,
                    end: (s.end_time * tick) as f32,
                    a: s.value as f32,
                    b: s.value as f32,
                    floor: 0.,
                })
                .collect(),
        );
        let line = Line {
            layers: vec![Layer { x, y, rot, alpha, alpha_default: 1. }],
            speed:if speed.is_empty(){Vec::new()}else{vec![speed]},
            father: -1,
            rotate_with_father: false,
            zero_before: false,
            order:(0,index),ui:None,visuals:Visuals::default(),cover:true,pec_clock:None,
        };
        for (above, side) in [(true, raw.notes_above), (false, raw.notes_below)] {
            for input in side {
                let kind = match input.kind {
                    1 => Kind::Tap,
                    2 => Kind::Drag,
                    3 => Kind::Hold,
                    4 => Kind::Flick,
                    k => return Err(format!("未知音符类型 {k}")),
                };
                let time = (input.time * tick) as f32;
                let duration = if kind == Kind::Hold {
                    (input.hold_time.max(0.) * tick) as f32
                } else {
                    0.
                };
                notes.push(Note {
                    kind,
                    line: index,
                    time,
                    end: time + duration,
                    x: 90. * input.position_x,
                    speed: input.speed,
                    tint:WHITE,
                    width:1.,opacity:1.,lead:f32::INFINITY,y_offset:0.,decorative:false,
                    above,
                    floor: line.floor_at(time),
                    tail_floor:None,
                    highlight: false,
                    community_highlight:false,
                    state: State::Waiting,
                });
            }
        }
        lines.push(line);
    }
    Ok((lines, notes, chart.offset))
}

// ---------------------------------------------------------------------------
// RPE decoding
// ---------------------------------------------------------------------------

fn beat_value(beat: &[f64; 3]) -> f64 {
    if beat[2] == 0. { beat[0] } else { beat[0] + beat[1] / beat[2] }
}

/// Convert a beat position to seconds using the chart BPM list. `factor` is
/// the line's bpmfactor: the effective BPM is `bpm / factor`.
fn beat_to_sec(bpms: &[(f64, f64)], beat: f64, factor: f64) -> f64 {
    if beat<0. {return beat*60.*factor/bpms[0].1;}
    let mut sec = 0.;
    for i in 0..bpms.len() {
        let start = if i == 0 { 0. } else { bpms[i].0 };
        let next = if i + 1 < bpms.len() { bpms[i + 1].0 } else { f64::INFINITY };
        let bpm = bpms[i].1 / factor;
        if beat <= next {
            let upto = beat.max(start);
            sec += (upto - start) * 60. / bpm;
            return sec;
        }
        if next > start {
            sec += (next - start) * 60. / bpm;
        }
    }
    sec
}

fn rpe_events(
    list: Option<Vec<RpeEvent>>,
    bpms: &[(f64, f64)],
    factor: f64,
    scale: f32,
) -> Vec<Event> {
    let mut out: Vec<Event> = list
        .unwrap_or_default()
        .into_iter()
        .map(|e| Event {
            start_time: beat_to_sec(bpms, beat_value(&e.start_time), factor) as f32,
            end_time: beat_to_sec(bpms, beat_value(&e.end_time), factor) as f32,
            a: e.start * scale,
            b: e.end * scale,
            ease:e.curve(),
        })
        .collect();
    out.sort_by(|a, b| a.start_time.total_cmp(&b.start_time));
    out
}

fn decode_rpe(chart: RpeChart,speed_170:bool,pec:bool) -> Result<(Vec<Line>, Vec<Note>, f32), String> {
    let version=chart.meta.version.as_u64().or_else(||chart.meta.version.as_str()?.parse().ok()).unwrap_or(0);
    let easing=speed_170 && version>=170;
    let mut bpms: Vec<(f64, f64)> = chart
        .bpm_list
        .iter()
        .map(|b| (beat_value(&b.start_time), b.bpm))
        .collect();
    bpms.sort_by(|a, b| a.0.total_cmp(&b.0));
    // A BPM list is mandatory for timing, but be forgiving when it is missing.
    if bpms.is_empty() {
        bpms.push((0., 120.));
    }
    for (_, bpm) in &bpms {
        if *bpm <= 0. {
            return Err("RPE 谱面的 BPM 无效".into());
        }
    }
    let pec_clock=pec.then(|| std::sync::Arc::<[(f64,f64)]>::from(bpms.as_slice()));
    let mut lines = Vec::with_capacity(chart.judge_line_list.len());
    let mut notes = Vec::new();
    for (index, raw) in chart.judge_line_list.into_iter().enumerate() {
        let factor = if raw.bpm_factor > 0. { raw.bpm_factor } else { 1. };
        let mut speeds = Vec::new();
        let mut layers = Vec::new();
        for layer in raw.event_layers.into_iter().flatten().flatten() {
            if let Some(list) = layer.speed_events && !list.is_empty() {
                // Legacy speed ramps are linear. Only newer charts can opt in
                // to easing. Subdivide non-linear ramps once, at import time.
                let mut stream=Vec::with_capacity(list.len());
                for s in list {
                    let start=beat_to_sec(&bpms,beat_value(&s.start_time),factor) as f32;
                    let end=beat_to_sec(&bpms,beat_value(&s.end_time),factor) as f32;
                    let (a,b)=(s.start/RPE_SPEED,s.end/RPE_SPEED);
                    if easing && end>start && a!=b && (s.easing_type>1||s.bezier!=0) {
                        let curve=s.curve();
                        let n=((end-start)*120.).ceil().clamp(12.,192.) as usize;
                        if stream.len()+n>1_000_000{return Err("速度事件过多".into());}
                        let mut previous=(start,a);
                        for step in 1..=n{
                            let t=step as f32/n as f32;
                            let next=if step==n{(end,b)}else{(start+t*(end-start),a+curve.apply(t)*(b-a))};
                            stream.push(Speed{start:previous.0,end:next.0,a:previous.1,b:next.1,floor:0.});
                            previous=next;
                        }
                    }else{stream.push(Speed{start,end,a,b,floor:0.});}
                }
                speeds.push(rpe_speed(stream));
            }
            layers.push(Layer {
                x: rpe_events(layer.move_x_events, &bpms, factor, 1600. / RPE_WIDTH),
                y: rpe_events(layer.move_y_events, &bpms, factor, -900. / RPE_HEIGHT),
                rot: rpe_events(layer.rotate_events, &bpms, factor, -1.),
                alpha: rpe_events(layer.alpha_events, &bpms, factor, if pec{1.}else{1. / 255.}),
                alpha_default: 0.,
            });
        }
        if layers.is_empty() {
            layers.push(Layer { alpha_default: 1., ..Default::default() });
        }else if layers.iter().all(|l|l.alpha.is_empty()){
            layers[0].alpha_default=1.;
        }
        let line = Line {
            layers,
            speed: speeds,
            father: raw.father,
            rotate_with_father: raw.rotate_with_father,
            zero_before: true,
            order:(raw.z_order,index),
            ui:raw.attach_ui.filter(|s|!s.is_empty()),
            visuals:Visuals::new(raw.extended,raw.controls,&bpms,factor),
            cover:raw.is_cover==1,
            pec_clock:pec_clock.clone(),
        };
        for input in raw.notes.unwrap_or_default() {
            let kind = match input.kind {
                2 => Kind::Hold,
                3 => Kind::Flick,
                4 => Kind::Drag,
                _ => Kind::Tap,
            };
            let time = beat_to_sec(&bpms, beat_value(&input.start_time), factor) as f32;
            let end = if kind == Kind::Hold {
                let e = input
                    .end_time
                    .as_ref()
                    .map(|b| beat_to_sec(&bpms, beat_value(b), factor) as f32)
                    .unwrap_or(time);
                e.max(time)
            } else {
                time
            };
            notes.push(Note {
                kind,
                line: index,
                time,
                end,
                x: input.position_x * (1600. / RPE_WIDTH),
                speed: input.speed,
                tint:input.tint.map_or(WHITE,|[r,g,b]|Color::from_rgba(r,g,b,255)),
                width:input.size.clamp(0.,100.),opacity:(input.alpha.unwrap_or(255.)/255.).clamp(0.,1.),
                lead:input.visible_time.unwrap_or(f32::INFINITY),y_offset:input.y_offset*input.speed,
                decorative:input.is_fake!=0,
                above: input.above == 1,
                floor: line.floor_at(time),
                tail_floor:(kind==Kind::Hold).then(||line.floor_at(end)),
                highlight: false,
                community_highlight:false,
                state: State::Waiting,
            });
        }
        lines.push(line);
    }
    Ok((lines, notes, (chart.meta.offset / 1000.) as f32))
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

#[cfg(test)]
fn decode(data:&[u8])->Result<(Vec<Line>, Vec<Note>, f32), String>{decode_with_speed(data,false).map(|(l,n,o,_)|(l,n,o))}
type Decoded=(Vec<Line>, Vec<Note>, f32, super::noise::Field);
#[allow(dead_code)] // embedded charts: kept for tests and callers without a sidecar
pub(super) fn decode_with_speed(data: &[u8],speed_170:bool) -> Result<Decoded, String> {
    decode_with_speed_blocks(data,speed_170,None)
}
/// Only RPE charts without an embedded list (or with a null list) consult an
/// external `blockAreaList` file. Keeping this check before file discovery
/// means stale or ambiguous sidecars can never override an embedded list.
pub(crate) fn sidecar_needed(data:&[u8])->bool{
    let data=data.strip_prefix(&[0xef,0xbb,0xbf]).unwrap_or(data);
    let Ok(value)=serde_json::from_slice::<serde_json::Value>(data) else{return false;};
    let is_rpe=value.get("BPMList").is_some()||value.get("META").is_some();
    if !is_rpe{return false;}
    value.get("blockAreaList").or_else(||value.get("BlockAreaList"))
        .is_none_or(serde_json::Value::is_null)
}
/// `blocks` is an optional external `blockAreaList` file and its label. It is
/// only consulted for RPE charts without an embedded list; an explicit list
/// (including an empty one) always takes precedence.
pub(super) fn decode_with_speed_blocks(data: &[u8],speed_170:bool,blocks:Option<(&[u8],&str)>) -> Result<Decoded, String> {
    let mut noise=super::noise::Field::default();
    let data=data.strip_prefix(&[0xef,0xbb,0xbf]).unwrap_or(data);
    let (mut lines,mut notes,offset)=if data.iter().find(|b|!b.is_ascii_whitespace())!=Some(&b'{'){
        pec::decode_text(std::str::from_utf8(data).map_err(|_|"不支持此二进制谱面格式")?)?
    }else{
    let value: serde_json::Value =
        serde_json::from_slice(data).map_err(|e| format!("谱面解析失败 {e}"))?;
    let is_rpe = value.get("BPMList").is_some() || value.get("META").is_some();
    if is_rpe {
        let mut chart: RpeChart =
            serde_json::from_value(value).map_err(|e| format!("RPE 谱面解析失败 {e}"))?;
        // Next noise areas are timed by the chart's global BPMList, never by
        // a judge line's bpmfactor or by the audio offset.
        let bpms:Vec<(f64,f64)>=chart.bpm_list.iter()
            .map(|b|(beat_value(&b.start_time),b.bpm)).collect();
        let parsed=match chart.block_area_list.take(){
            Some(list)=>super::noise::parse_embedded(list,&bpms)?,
            None=>match blocks{
                Some((bytes,label))=>{
                    let native=super::noise::parse_sidecar(bytes)
                        .map_err(|e|format!("Invalid blockAreaList file {label}: {e}"))?;
                    super::noise::Parsed{native,next:Vec::new()}
                }
                None=>super::noise::Parsed{native:Vec::new(),next:Vec::new()},
            },
        };
        let single=chart.noise_area_options.ignore_triple_inversion;
        noise=super::noise::Field::from_parts(parsed.native,parsed.next,single);
        decode_rpe(chart,speed_170,false)?
    } else {
        let mut chart: PeChart =
            serde_json::from_value(value).map_err(|e| format!("谱面解析失败 {e}"))?;
        let areas=super::noise::parse_native(std::mem::take(&mut chart.areas))?;
        noise=super::noise::Field::new(areas);
        decode_pe(chart)?
    }};
    if notes.is_empty() {
        return Err("谱面中没有音符".into());
    }
    if !offset.is_finite() || lines.len()>8192 || notes.iter().any(|n|!n.time.is_finite()||!n.end.is_finite()||!n.floor.is_finite()){
        return Err("谱面包含异常的时间或判定线数据".into());
    }
    if lines.iter().enumerate().any(|(i,l)|l.father>=i as i32){
        resolve_parents(&mut lines,&mut notes)?;
    }
    notes.sort_by(|a, b| a.time.total_cmp(&b.time));
    let mut prev=None::<usize>;
    for i in 0..notes.len() {
        // Phira's double hint considers simultaneous decorative notes too.
        // They still never enter scoring, input, or native hint detection.
        if i>0 && notes[i].time==notes[i-1].time{
            notes[i].community_highlight=true;
            notes[i-1].community_highlight=true;
        }
        if notes[i].decorative{continue;}
        if let Some(p)=prev && notes[i].time - notes[p].time < 0.001 {
            notes[i].highlight = true;
            notes[p].highlight = true;
        }
        prev=Some(i);
    }
    Ok((lines, notes, offset, noise))
}

/// RPE line indices are identifiers, not a draw-order guarantee.
fn resolve_parents(lines:&mut Vec<Line>,notes:&mut [Note])->Result<(),String>{
    let mut kids=vec![Vec::new();lines.len()];
    let mut order=Vec::new();
    for (i,line) in lines.iter().enumerate(){
        if line.father<0{order.push(i);}
        else{kids.get_mut(line.father as usize).ok_or("判定线的父级不存在")?.push(i);}
    }
    let mut at=0;
    while at<order.len(){order.extend_from_slice(&kids[order[at]]);at+=1;}
    if order.len()!=lines.len(){return Err("判定线存在循环父级".into());}
    let mut remap=vec![0;lines.len()];
    let mut old=std::mem::take(lines).into_iter().map(Some).collect::<Vec<_>>();
    for (i,&which) in order.iter().enumerate(){
        remap[which]=i;
        let mut line=old[which].take().unwrap();
        if line.father>=0{line.father=remap[line.father as usize] as i32;}
        lines.push(line);
    }
    for n in notes{n.line=remap[n.line];}
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn official_stroke_follows_camera_height_even_on_rotated_tablet_lines() {
        for (axis,h,length,thickness) in [
            (super::vec2(1.,0.),900.,5184.,6.75),
            (super::vec2(0.,1.),1080.,6220.8,8.1),
            (super::vec2(0.6,0.8*4./3.),1200.,6912.,9.),
        ] {
            let (half,width)=super::official_stroke(axis,h);
            assert!((2.*half.length()-length).abs()<0.01);
            assert!((width-thickness).abs()<0.001);
            assert!(half.normalize().distance(axis.normalize())<0.00001);
        }
    }
    use super::*;

    const RPE: &[u8] = br#"{
        "META":{"RPEVersion":160,"offset":100},
        "BPMList":[{"bpm":120,"startTime":[0,0,1]},{"bpm":240,"startTime":[4,0,1]}],
        "judgeLineList":[
            {"bpmfactor":1.0,"father":-1,
             "eventLayers":[{
               "moveXEvents":[{"start":0,"end":675,"startTime":[0,0,1],"endTime":[2,0,1],"easingType":1}],
               "rotateEvents":[{"start":0,"end":90,"startTime":[0,0,1],"endTime":[2,0,1],"easingType":5}],
               "alphaEvents":[{"start":0,"end":255,"startTime":[0,0,1],"endTime":[2,0,1]}],
               "speedEvents":[{"start":4.5,"end":4.5,"startTime":[0,0,1],"endTime":[2,0,1]}]
             }],
             "notes":[
               {"type":1,"startTime":[1,0,1],"endTime":[1,0,1],"positionX":337.5,"above":1,"speed":1,"isFake":0},
               {"type":2,"startTime":[2,0,1],"endTime":[4,0,1],"positionX":0,"above":0,"speed":1,"isFake":0},
               {"type":4,"startTime":[5,0,1],"endTime":[5,0,1],"positionX":0,"above":1,"speed":1,"isFake":0},
               {"type":3,"startTime":[6,0,1],"endTime":[6,0,1],"positionX":0,"above":1,"speed":1,"isFake":0},
               {"type":1,"startTime":[7,0,1],"endTime":[7,0,1],"positionX":0,"above":1,"speed":1,"isFake":1}
             ]},
            {"father":0,"rotateWithFather":true,
             "eventLayers":[{
               "rotateEvents":[{"start":0,"end":45,"startTime":[0,0,1],"endTime":[1,0,1]}],
               "alphaEvents":[{"start":255,"end":255,"startTime":[0,0,1],"endTime":[1,0,1]}]
             }],
             "notes":[]}
        ]}"#;

    #[test]
    fn rpe_times_notes_and_layers() {
        let (lines, notes, offset) = decode(RPE).unwrap();
        assert_eq!(lines.len(), 2);
        assert!((offset - 0.1).abs() < 1e-6, "{offset}");
        assert_eq!(notes.iter().filter(|n|!n.decorative).count(), 4);
        assert!(notes[4].decorative);
        assert!(matches!(notes[0].kind, Kind::Tap));
        assert!(matches!(notes[1].kind, Kind::Hold));
        assert!(matches!(notes[2].kind, Kind::Drag));
        assert!(matches!(notes[3].kind, Kind::Flick));
        // Beat 1 at 120 BPM = 0.5 s; x 337.5 in 1350-space = 400 px.
        assert!((notes[0].time - 0.5).abs() < 1e-5, "{}", notes[0].time);
        assert!((notes[0].x - 400.).abs() < 1e-3, "{}", notes[0].x);
        assert!(notes[0].above);
        // Hold beat 2..4 = 1.0..2.0 s; after beat 4 the BPM is 240.
        assert!((notes[1].time - 1.0).abs() < 1e-5);
        assert!((notes[1].end - 2.0).abs() < 1e-5);
        assert!(!notes[1].above);
        assert!((notes[2].time - 2.25).abs() < 1e-5, "{}", notes[2].time);
        assert!((notes[3].time - 2.5).abs() < 1e-5, "{}", notes[3].time);

        // Line 0 at 0.5 s: moveX linear halfway -> +400 px; rotation quad-in
        // halfway -> 22.5 deg; alpha halfway -> 0.5; floor 0.5 s.
        let p = lines[0].at(0.5, None);
        assert!((p.origin.x - 1200.).abs() < 1e-2, "{:?}", p.origin);
        assert!((p.origin.y - 450.).abs() < 1e-2, "{:?}", p.origin);
        assert!((p.angle.to_degrees() - 22.5).abs() < 1e-2, "{}", p.angle.to_degrees());
        assert!((p.alpha - 0.5).abs() < 1e-3, "{}", p.alpha);
        assert!((p.floor - 0.5).abs() < 1e-5, "{}", p.floor);
        // A finished event holds speed, so the floor continues to grow.
        let p = lines[0].at(1.5, None);
        assert!((p.floor - 1.5).abs() < 1e-5, "{}", p.floor);
        assert!((p.origin.x - 1600.).abs() < 1e-2, "{:?}", p.origin);
        assert!((p.alpha - 1.).abs() < 1e-3);

        // Line 1 inherits line 0's position and rotation at 0.5 s.
        let pf = lines[0].at(0.5, None);
        let pc = lines[1].at(0.5, Some(pf));
        assert!((pc.origin.x - 1200.).abs() < 1e-2, "{:?}", pc.origin);
        assert!((pc.angle.to_degrees() - 67.5).abs() < 1e-2, "{}", pc.angle.to_degrees());
        assert!((pc.alpha - 1.).abs() < 1e-3);
    }

    #[test]
    fn phira_parent_order_and_170_speed(){
        let bytes=br#"{"META":{"RPEVersion":"170","offset":-100},"BPMList":[{"bpm":60}],
            "judgeLineList":[{"father":1,"rotateWithFather":1,
                "eventLayers":[{"speedEvents":[{"start":0,"end":4.5,"startTime":[0,0,1],"endTime":[1,0,1],"easingType":5}]}],
                "notes":[{"type":1,"startTime":[2,0,1],"isFake":false}]},
                {"eventLayers":[{"moveXEvents":[{"start":135,"end":135}]}]}]}"#;
        let (lines,n,offset,_)=decode_with_speed(bytes,true).unwrap();
        assert_eq!(n[0].line,1);
        assert_eq!(lines[1].father(),0);
        let p=lines[0].at(1.,None);
        assert_eq!(lines[1].at(1.,Some(p)).origin.x,960.);
        assert!((offset+0.1).abs()<1e-6);
        assert!((n[0].floor-4./3.).abs()<0.0001);
        let (_,linear,_,_)=decode_with_speed(bytes,false).unwrap();
        assert_eq!(linear[0].floor,1.5);
        let cycle=br#"{"META":{},"judgeLineList":[{"father":0,"notes":[{}]}]}"#;
        assert!(decode(cycle).is_err());
    }

    #[test]
    fn extended_tracks_and_parent_orbit(){
        let bytes=br#"{"META":{},"BPMList":[{"bpm":60}],"judgeLineList":[
            {"father":1,"isCover":0,"zOrder":4,"eventLayers":[{
                "moveXEvents":[{"start":135,"end":135}],
                "alphaEvents":[{"start":-10,"end":-10},{"start":0,"end":0,"startTime":[1,0,1]}]}],
             "extended":{"scaleXEvents":[{"start":1,"end":3,"endTime":[2,0,1]}],
                "textEvents":[{"start":"a","end":"abc","endTime":[2,0,1]}],
                "colorEvents":[{"start":[255,0,0],"end":[0,0,255],"endTime":[2,0,1]}]},
             "sizeControl":[{"x":0,"size":1},{"x":200,"size":3,"easing":5}],
             "notes":[{"speed":-1,"size":15,"tint":[0,255,0]}]},
            {"eventLayers":[{"rotateEvents":[{"start":90,"end":90}]}]},
            {"attachUI":"score","eventLayers":[]} ]}"#;
        let (lines,notes,_)=decode(bytes).unwrap();
        let child=&lines[notes[0].line];
        assert_eq!(child.order,(4,0));
        assert_eq!(lines[1].ui.as_deref(),Some("score"));
        let parent=lines[0].at(0.,None);
        let p=child.at(0.,Some(parent));
        assert!(p.origin.distance(vec2(800.,610.))<0.01);
        assert_eq!(p.angle,0.);
        assert!(p.hidden&&!p.cover);
        assert!(!child.at(1.,Some(parent)).hidden);
        assert_eq!(notes[0].width,15.);
        assert_eq!(notes[0].tint,Color::new(0.,1.,0.,1.));
        let v=&child.visuals;
        assert_eq!(v.text(1.).unwrap(),"ab");
        assert_eq!(v.scale(1.),vec2(2.,1.));
        assert_eq!(v.color(1.,WHITE),Color::new(0.5,0.,0.5,1.));
        assert_eq!(v.note(100.,1.).2,1.5);
        assert_eq!(ease_kind(18,0.),0.);
        assert_eq!(ease_kind(18,1.),1.);
    }

    #[test]
    fn pec_negative_alpha_and_beat_horizon(){
        let (lines,_,_)=decode(b"150\nbp 0 60\nbp 4 120\nca 0 0 -1\nca 0 1 -2\nca 0 2 -130\nca 0 6 255\ncv 0 0 7\nn1 0 6 0 1 0").unwrap();
        let pose=|t|lines[0].at(t,None);
        assert!(pose(0.).hidden);
        assert!(!pose(1.).hidden && pose(1.).alpha==0.);
        assert_eq!(pose(3.).visible_until,5.);
        assert_eq!(pose(5.).alpha,1.);
        assert!((pose(1.).scroll-450.*7./5.85).abs()<0.001);
    }

    #[test]
    fn christmas_one_beat_speed_continues_through_last_note(){
        let events=rpe_speed(vec![Speed{start:0.,end:0.48,a:8.5/RPE_SPEED,b:8.5/RPE_SPEED,floor:0.}]);
        for second in [0.,0.25,0.48,0.5,1.,12.,30.,55.92,60.]{
            let floor=Line::layer_floor(&events,second,true);
            assert!((floor-f64::from(second)*8.5/4.5).abs()<1e-5);
        }
        let delta=Line::layer_floor(&events,30.25,true)-Line::layer_floor(&events,30.,true);
        assert!((delta*540.-255.).abs()<1e-4);
    }

    #[test]
    fn rpe_speed_preserves_ramps_and_explicit_stops(){
        let key=|start,end,a,b|Speed{start,end,a,b,floor:0.};
        let keys=rpe_speed(vec![key(0.,1.,1.,3.),key(3.,4.,0.,0.),key(5.,5.,2.,2.)]);
        let floor=|t|Line::layer_floor(&keys,t,true);
        for (t,expected) in [(0.,0.),(0.5,0.75),(1.,2.),(2.,5.),(3.,8.),(4.,8.),(5.,8.),(6.,10.)]{
            assert!((floor(t)-expected).abs()<1e-5,"t={t} floor={}",floor(t));
        }
    }

    #[test]
    fn easings_and_bezier() {
        assert!((ease_kind(1, 0.3) - 0.3).abs() < 1e-6);
        assert!((ease_kind(4, 0.5) - 0.75).abs() < 1e-6);
        assert!((ease_kind(5, 0.5) - 0.25).abs() < 1e-6);
        assert!((ease_kind(8, 0.5) - 0.875).abs() < 1e-6);
        assert!((ease_kind(26, 1.0) - 1.0).abs() < 1e-5);
        assert!((ease_kind(24, 1.0) - 1.0).abs() < 1e-6);
        assert!((ease_kind(29, 0.0)).abs() < 1e-6);
        // A straight-line bezier with control points on the diagonal is linear.
        let line = bezier_y(&[1. / 3., 1. / 3., 2. / 3., 2. / 3.], 0.4);
        assert!((line - 0.4).abs() < 1e-4, "{line}");
        // Easing window: only the right half of the timeline animates.
        let ease = Ease::new(1, 0.5, 1.0, &[0.; 4], false);
        assert!((ease.apply(0.25)).abs() < 1e-6);
        assert!((ease.apply(0.75) - 0.5).abs() < 1e-6);
    }
}
