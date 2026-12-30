//! Rhythm engine. The caller supplies absolute song seconds, including any
//! user calibration. Chart offsets are applied once, inside this module.
mod chart;
mod hit;
mod input;
mod noise;
mod render;
pub use hit::{HitStyle, CALIBRATION_NOTE_WIDTH};

use chart::{Line, Pose};
use input::{Contact, GOOD, Inputs, PERFECT};
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};
pub(crate) mod effects;

#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug)]
pub struct Stats {
    pub score: u32,
    pub accuracy: f32,
    pub combo: u32,
    pub max_combo: u32,
    pub perfect: u32,
    pub good: u32,
    pub bad: u32,
    pub miss: u32,
    pub total: u32,
    pub early: u32,
    pub late: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Tap,
    Drag,
    Hold,
    Flick,
}

#[derive(Clone, Copy, PartialEq)]
enum Grade {
    Perfect,
    Early,
    Late,
    Bad,
    Miss,
}

impl Grade {
    fn at(delta: f32) -> Self {
        if delta.abs() <= PERFECT {
            Self::Perfect
        } else if delta < -GOOD {
            Self::Bad
        } else if delta < 0. {
            Self::Early
        } else {
            Self::Late
        }
    }
}

impl Stats {
    fn record(&mut self, grade: Grade) {
        match grade {
            Grade::Perfect => self.perfect += 1,
            Grade::Early | Grade::Late => {
                self.good += 1;
                if grade == Grade::Early {
                    self.early += 1;
                } else {
                    self.late += 1;
                }
            }
            Grade::Bad => self.bad += 1,
            Grade::Miss => self.miss += 1,
        }
        if matches!(grade, Grade::Bad | Grade::Miss) {
            self.combo = 0;
        } else {
            self.combo += 1;
            self.max_combo = self.max_combo.max(self.combo);
        }
        let played = self.perfect + self.good + self.bad + self.miss;
        let weighted = f64::from(self.perfect) + 0.65 * f64::from(self.good);
        self.accuracy = (weighted / f64::from(played)) as f32;
        self.score = ((900_000. * weighted + 100_000. * f64::from(self.max_combo))
            / f64::from(self.total))
            .round() as u32;
    }
}

#[derive(Clone, Copy)]
enum State {
    Waiting,
    // A drag or flick that was performed early locks in at the beat.
    Armed,
    Holding {
        grade: Grade,
        contact: f32,
        pulse: f32,
    },
    Done,
    Missed,
}

struct Note {
    kind: Kind,
    line: usize,
    time: f32,
    end: f32,
    x: f32,
    speed: f32,
    tint: Color,
    width:f32, opacity:f32, lead:f32, y_offset:f32, decorative:bool,
    above: bool,
    floor: f64,
    /// RPE holds use the integrated line motion through the tail. Native
    /// charts encode the hold-body velocity directly on the note.
    tail_floor: Option<f64>,
    highlight: bool,
    community_highlight: bool,
    state: State,
}

struct Effect {
    position: Vec2,
    angle: f32,
    grade: Grade,
    time: f32,
}

/// Whether the chart may use an external `blockAreaList` file.
pub(crate) fn needs_block_sidecar(data:&[u8])->bool{chart::sidecar_needed(data)}
pub(crate) fn sidecar_for(path:&str,data:&[u8])->Result<Option<String>,String>{
    if needs_block_sidecar(data){noise::find_sidecar(path)}else{Ok(None)}
}

pub struct Play {
    noise: noise::Field,
    mirror: bool,
    community: bool,
    chart_aspect: f32,
    force_aspect: bool,
    chart_fx: effects::ChartEffects,
    line_order: Vec<usize>,
    highlight:bool,
    fc_indicator:bool,
    lines: Vec<Line>,
    notes: Vec<Note>,
    decorations:Vec<Note>,
    offset: f32,
    until: f32,
    next: usize,
    stats: Stats,
    inputs: Inputs,
    effects: Vec<Effect>,
}

/// Scroll normal with the aspect-scaled magnitude but kept perpendicular to
/// the scaled judge line. Using the affine-transformed direction itself made
/// rotated notes move diagonally relative to their sprites on tall windows.
fn scaled_scroll_normal(axis: Vec2, original_normal: Vec2, scale: Vec2) -> Vec2 {
    let length = vec2(original_normal.x * scale.x, original_normal.y * scale.y).length();
    vec2(axis.y, -axis.x).normalize_or_zero() * length
}

impl Play {
    pub fn new(data: &[u8]) -> Result<Self, String> {
        Self::with_options(data,0.,false)
    }
    pub fn with_options(data:&[u8],package_offset:f32,speed_170:bool)->Result<Self,String>{
        Self::with_blocks(data,None,package_offset,speed_170)
    }
    /// `blocks` is an external official `blockAreaList` file. It is used only
    /// when an RPE chart has no embedded list; explicit lists take precedence.
    pub fn with_blocks(data:&[u8],blocks:Option<(&[u8],&str)>,package_offset:f32,speed_170:bool)->Result<Self,String>{
        let (lines, notes, chart_offset, noise) = chart::decode_with_speed_blocks(data,speed_170,blocks)?;
        // Resolve parents in topological order, but draw in the author's order.
        let mut line_order:Vec<_>=(0..lines.len()).filter(|&i|lines[i].ui.is_none()).collect();
        line_order.sort_by_key(|&i|lines[i].order);
        let (notes,decorations):(Vec<_>,Vec<_>)=notes.into_iter().partition(|n|!n.decorative);
        if notes.is_empty(){return Err("谱面没有可判定的音符".into());}
        let offset=chart_offset+package_offset;
        let last = notes.iter().map(|n| n.end).fold(0., f32::max);
        let stats = Stats {
            total: notes.len() as u32,
            accuracy: 1.,
            ..Default::default()
        };
        Ok(Self {
            mirror: false,
            community: false,
            chart_aspect: crate::data::default_aspect_ratio(),
            force_aspect: false,
            chart_fx: effects::ChartEffects::default(),
            line_order,
            noise,
            highlight:true,
            fc_indicator:true,
            lines,
            notes,
            decorations,
            offset,
            until: last + offset + 1.,
            next: 0,
            stats,
            inputs: Inputs::default(),
            effects: Vec::new(),
        })
    }
    /// Read a chart and its optional official `blockAreaList` sidecar. A
    /// chart-specific `<chart>.blockAreaList.json` is preferred over a shared
    /// `blockAreaList.json`; ambiguous exports are reported, not guessed.
    pub fn load_file(path:&str,package_offset:f32,speed_170:bool)->Result<Self,String>{
        let bytes=std::fs::read(path).map_err(|e|format!("{path}  {e}"))?;
        let sidecar=sidecar_for(path,&bytes)?;
        let block=match &sidecar{
            Some(file)=>{
                let bytes=std::fs::read(file).map_err(|e|format!("{file}  {e}"))?;
                Some((bytes,file.clone()))
            }
            None=>None,
        };
        Self::with_blocks(&bytes,block.as_ref().map(|(data,file)|(data.as_slice(),file.as_str())),package_offset,speed_170).map(|mut play|{
            if let Some(dir)=std::path::Path::new(path).parent(){
                play.chart_fx=effects::load_for(dir);
            }
            play
        })
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }

    pub fn set_visual_options(&mut self,highlight:bool,fc_indicator:bool){
        self.highlight=highlight;
        self.fc_indicator=fc_indicator;
    }

    pub fn set_community(&mut self,enabled:bool){
        self.community=enabled;
    }

    /// Phira's `aspectRatio`/`forceAspectRatio` (16:9 when absent).
    pub fn set_chart_aspect(&mut self,aspect:f32,force:bool){
        self.chart_aspect=if aspect.is_finite(){aspect.clamp(0.1,10.)}else{crate::data::default_aspect_ratio()};
        self.force_aspect=force;
    }
    pub(crate) fn chart_effects(&self)->&effects::ChartEffects{&self.chart_fx}
    pub(crate) fn effect_time(&self,time:f32)->f32{time-self.offset}
    fn chart_scale(&self, canvas: Rect)->Vec2{
        // Local charts use the entire fitted play area. Only an explicit
        // aspect or a community package opts into Phira's letterboxing.
        if !self.community && !self.force_aspect
            && self.chart_aspect == crate::data::default_aspect_ratio()
        {
            return vec2(canvas.w / crate::ui::W, canvas.h / crate::ui::H);
        }
        crate::ui::chart_scale_for_aspect(canvas,self.chart_aspect,self.force_aspect)
    }
    /// Visible chart area before the full-screen backdrop/HUD. Phira letterboxes
    /// this area when the device is wider than the chart's aspectRatio.
    pub(crate) fn chart_viewport(&self)->Rect{
        let b=crate::ui::bounds();
        let scale=self.chart_scale(b);
        let width=crate::ui::W*scale.x;
        let height=crate::ui::H*scale.y;
        Rect::new(b.center().x-width*0.5,b.center().y-height*0.5,width,height)
    }

    pub fn end_time(&self) -> f32 {
        self.until
    }

    /// Reflect the chart in screen space, including moving judge lines.
    /// Negating the local coordinate keeps the strike effects and hit tests aligned.
    pub fn set_mirror(&mut self, enabled:bool){
        if self.mirror != enabled {
            self.mirror=enabled;
            for n in self.notes.iter_mut().chain(&mut self.decorations) {n.x = -n.x;}
        }
    }

    pub fn update(&mut self, time: f32, autoplay: bool) -> Vec<u8> {
        let mut contacts = if autoplay {
            Vec::new()
        } else {
            self.inputs.poll(time)
        };
        let now = time - self.offset;
        let viewport = self.chart_viewport();
        self.noise.update(now, self.mirror, &mut contacts, viewport);
        self.advance(now, autoplay, &mut contacts)
    }

    fn poses(&self, now: f32) -> Vec<Pose> {
        let mut out = Vec::with_capacity(self.lines.len());
        for (i, l) in self.lines.iter().enumerate() {
            // RPE father lines must be resolved before their children.
            let parent = if l.father() >= 0 && (l.father() as usize) < i {
                Some(out[l.father() as usize])
            } else {
                None
            };
            out.push(l.at(now, parent));
        }
        // Mirror only fully resolved poses so parent offsets are reflected once.
        if self.mirror {
            for p in &mut out {
                p.origin.x=1600.-p.origin.x;
                p.angle = -p.angle;
                p.axis.y = -p.axis.y;
                p.normal=vec2(p.axis.y,-p.axis.x);
            }
        }
        let scale=self.chart_scale(crate::ui::bounds());
        if (scale.x-1.).abs()>1e-6 || (scale.y-1.).abs()>1e-6 {
            for (p, line) in out.iter_mut().zip(&self.lines) {
                p.origin.x=800.+(p.origin.x-800.)*scale.x;
                p.origin.y=450.+(p.origin.y-450.)*scale.y;
                if line.native() && !self.community {
                    // PE rotation is an angle in screen space. Scale the
                    // lane and approach distances in local space before rotating.
                    p.axis *= scale.x;
                    p.normal *= scale.y;
                    continue;
                }
                let normal=p.normal;
                p.axis.x*=scale.x;
                p.axis.y*=scale.y;
                p.normal=scaled_scroll_normal(p.axis,normal,scale);
                p.angle=p.axis.y.atan2(p.axis.x);
            }
        }
        out
    }

    fn advance(&mut self, now: f32, auto: bool, contacts: &mut [Contact]) -> Vec<u8> {
        let mut sounds = Vec::new();
        let duration=crate::skin::with_active(|s|s.map_or(hit::DURATION,|s|s.info.hit_fx_duration.max(hit::DURATION)));
        self.effects.retain(|fx| now - fx.time < duration);
        let end = self.notes.partition_point(|n| n.time <= now + input::BAD);
        if self.next >= end {
            return sounds;
        }
        let poses = self.poses(now);
        let active = &mut self.notes[self.next..end];
        // Resolve each new press to one note, even in chords or dense streams.
        // This runs separately from passive drag and sustained hold tracking.
        if !auto {
            for c in contacts.iter_mut() {
                if !(c.pressed || c.flick) {
                    continue;
                }
                if let Some(i) = c.candidate(active, &poses, now) {
                    let n = &mut active[i];
                    if n.kind == Kind::Flick {
                        n.state = State::Armed;
                    } else {
                        let grade = Grade::at(now - n.time);
                        let bad_position = if grade == Grade::Bad {
                            let line = &self.lines[n.line];
                            Some(n.visual_position(line, poses[n.line], now, self.community))
                        } else {
                            None
                        };
                        Self::strike(n, poses[n.line], now, grade, bad_position,
                            &mut self.stats, &mut self.effects, &mut sounds);
                    }
                }
            }
        }
        for n in active {
            let pose = poses[n.line];
            let dt = now - n.time;
            match n.state {
                State::Waiting if auto && dt >= -1e-6 => {
                    Self::strike(n, pose, n.time, Grade::Perfect, None, &mut self.stats,
                        &mut self.effects, &mut sounds);
                }
                State::Waiting if dt > GOOD => {
                    n.state = State::Missed;
                    self.stats.record(Grade::Miss);
                }
                State::Waiting if n.kind == Kind::Drag && dt >= -GOOD
                    && contacts.iter().any(|c| c.reaches(n, pose)) => {
                    n.state = State::Armed;
                }
                _ => {}
            }
            if matches!(n.state, State::Armed) && dt >= 0. {
                Self::strike(n, pose, now, Grade::Perfect, None, &mut self.stats,
                    &mut self.effects, &mut sounds);
            }
            if let State::Holding { grade, mut contact, mut pulse } = n.state {
                if auto {
                    contact = now;
                } else if contact < now
                    && contacts.iter().any(|c| c.reaches(n, pose)) {
                    contact = now;
                }
                // A brief tracking dropout is allowed. The last 200 ms can
                // be released early, but a dropped long hold still misses.
                if now - contact > 0.080 && contact < n.end - 0.200 {
                    self.stats.record(Grade::Miss);
                    n.state = State::Missed;
                } else {
                    if now - pulse >= 0.140 && now < n.end {
                        self.effects.push(Effect {
                            position: pose.target(n.x),
                            angle: pose.angle,
                            grade,
                            time: now,
                        });
                        pulse = now;
                    }
                    if now >= n.end {
                        self.stats.record(grade);
                        n.state = State::Done;
                    } else {
                        n.state = State::Holding { grade, contact, pulse };
                    }
                }
            }
        }
        while self.next < self.notes.len()
            && matches!(self.notes[self.next].state, State::Done | State::Missed) {
            self.next += 1;
        }
        sounds
    }

    fn strike(n: &mut Note, pose: Pose, at: f32, grade: Grade, bad_position: Option<Vec2>, stats: &mut Stats,
        effects: &mut Vec<Effect>, sounds: &mut Vec<u8>) {
        if grade != Grade::Bad {
            sounds.push(match n.kind {
                Kind::Tap | Kind::Hold => 0,
                Kind::Drag => 1,
                Kind::Flick => 2,
            });
        }
        effects.push(Effect {
            position: bad_position.unwrap_or_else(|| pose.target(n.x)),
            angle: pose.angle,
            grade,
            time: at,
        });
        if n.kind == Kind::Hold {
            n.state = State::Holding { grade, contact: at, pulse: at };
        } else {
            stats.record(grade);
            n.state = State::Done;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::Data, data::resolve_audio};
    use rodio::{Decoder,Source};
    use std::{fs::{self,File},path::Path};
    const FIXTURE:&[u8]=br#"{"formatVersion":3,"offset":0.05,"judgeLineList":[{"bpm":60,
        "notesAbove":[{"type":1,"time":32,"positionX":2,"speed":1},{"type":3,"time":64,"holdTime":32,"positionX":0,"speed":1}],
        "notesBelow":[{"type":2,"time":96,"positionX":2,"speed":1},{"type":4,"time":128,"positionX":0,"speed":1}]}]}"#;

    #[test]
    fn phira_chart_aspect_letterboxes_the_chart_viewport(){
        let mut p=Play::new(FIXTURE).unwrap();
        p.set_community(true);
        crate::ui::set_test_canvas(Some(Rect{x:0.,y:0.,w:1600.,h:900.}));
        p.set_chart_aspect(4./3.,false);
        let view=p.chart_viewport();
        assert!((view.x-200.).abs()<1e-4&&(view.y).abs()<1e-4&&(view.w-1200.).abs()<1e-4&&(view.h-900.).abs()<1e-4,"{view:?}");
        crate::ui::set_test_canvas(Some(Rect{x:0.,y:-150.,w:1600.,h:1200.}));
        p.set_chart_aspect(16./9.,false);
        let view=p.chart_viewport();
        assert!((view.x).abs()<1e-4&&(view.y+150.).abs()<1e-4&&(view.w-1600.).abs()<1e-4&&(view.h-1200.).abs()<1e-4,"{view:?}");
        p.set_chart_aspect(16./9.,true);
        let view=p.chart_viewport();
        assert!((view.y).abs()<1e-4&&(view.h-900.).abs()<1e-4,"{view:?}");
        crate::ui::set_test_canvas(Some(Rect{x:0.,y:0.,w:1600.,h:900.}));
    }

    #[test]
    fn tall_chart_scales_scroll_normal_for_ipad_flow(){
        crate::ui::set_test_canvas(Some(Rect{x:0.,y:-150.,w:1600.,h:1200.}));
        let p=Play::new(FIXTURE).unwrap();
        let pose=p.poses(0.)[0];
        assert!((pose.normal-vec2(0.,-4./3.)).length()<1e-5,"{:?}",pose.normal);
        crate::ui::set_test_canvas(Some(Rect{x:0.,y:0.,w:1600.,h:900.}));
    }

    #[test]
    fn tall_rotated_note_keeps_perpendicular_scroll() {
        let original = Vec2::from_angle(0.6);
        let scale = vec2(1., 4. / 3.);
        let axis = vec2(original.x * scale.x, original.y * scale.y);
        let original_normal = vec2(original.y, -original.x);
        let normal = scaled_scroll_normal(axis, original_normal, scale);
        assert!(normal.dot(axis).abs() < 1e-5, "{normal:?} {axis:?}");
        let expected = vec2(original_normal.x * scale.x, original_normal.y * scale.y).length();
        assert!((normal.length() - expected).abs() < 1e-5);
    }

    #[test]
    fn simultaneous_tap_and_drag_both_judge_from_one_press(){
        const TAP_DRAG:&[u8]=br#"{"formatVersion":3,"offset":0,"judgeLineList":[{"bpm":60,
            "notesAbove":[{"type":1,"time":32,"positionX":0,"speed":1},{"type":2,"time":32,"positionX":0,"speed":1}]}]}"#;
        let mut p=Play::new(TAP_DRAG).unwrap();
        let time=p.notes[0].time;
        let mut finger=Contact{pressed:true,position:Some(vec2(800.,0.)),..Default::default()};
        p.advance(time,false,std::slice::from_mut(&mut finger));
        assert_eq!(p.stats.perfect,2);
        assert_eq!(p.stats.max_combo,2);
    }

    #[test]
    fn doubled_note_width_accepts_wider_hit(){
        let mut p=Play::new(FIXTURE).unwrap();
        let mut finger=Contact{pressed:true,position:Some(vec2(1280.,0.)),..Default::default()};
        let sounds=p.advance(0.89,false,std::slice::from_mut(&mut finger));
        assert_eq!(sounds,vec![0]);
        assert_eq!(p.stats().early,1);
    }

    #[test]
    fn holds_are_not_bound_to_their_starting_finger(){
        const TWO_HOLDS:&[u8]=br#"{"formatVersion":3,"offset":0,"judgeLineList":[{"bpm":60,
            "notesAbove":[
                {"type":3,"time":64,"holdTime":32,"positionX":0,"speed":1},
                {"type":3,"time":64,"holdTime":32,"positionX":0,"speed":1}
            ],"notesBelow":[]}]}"#;
        let mut p=Play::new(TWO_HOLDS).unwrap();
        let first=Contact{pressed:true,position:Some(vec2(800.,0.)),..Default::default()};
        let second=Contact{pressed:true,position:Some(vec2(800.,0.)),..Default::default()};
        assert_eq!(p.advance(2.,false,&mut [first,second]),vec![0,0]);
        // The first finger leaves immediately; the remaining contact must be
        // able to sustain both holds without being marked as already "used".
        let mut remaining=Contact{position:Some(vec2(800.,0.)),..Default::default()};
        assert!(p.advance(2.1,false,std::slice::from_mut(&mut remaining)).is_empty());
        p.advance(2.5,false,std::slice::from_mut(&mut remaining));
        p.advance(3.,false,std::slice::from_mut(&mut remaining));
        assert_eq!(p.stats().miss,0);
        assert_eq!(p.stats().perfect,2);
    }

    #[test]
    fn grades_and_input(){
        let mut p=Play::new(FIXTURE).unwrap();
        let mut finger=Contact{pressed:true,position:Some(vec2(980.,0.)),..Default::default()};
        assert_eq!(p.advance(0.89,false,std::slice::from_mut(&mut finger)),vec![0]);
        assert_eq!(p.stats().early,1);
        p.advance(2.,false,std::slice::from_mut(&mut finger));
        p.advance(2.18,false,&mut []);
        assert_eq!(p.stats().miss,1);
        finger.pressed=false;
        assert_eq!(p.advance(3.,false,std::slice::from_mut(&mut finger)),vec![1]);
        finger.flick=true;
        assert_eq!(p.advance(4.,false,&mut [finger]),vec![2]);
        assert_eq!(p.stats().max_combo,2);
        assert_eq!(p.stats().perfect,2);
        assert_eq!(p.stats().score,646250);
    }

    #[test]
    fn bad_effect_uses_note_position() {
        let mut p = Play::new(FIXTURE).unwrap();
        let tap = p.notes.iter().position(|n| n.kind == Kind::Tap).unwrap();
        let line = p.notes[tap].line;
        let time = p.notes[tap].time - 0.17;
        let pose = p.poses(time)[line];
        let line_position = pose.target(p.notes[tap].x);
        let note_position = p.notes[tap].visual_position(&p.lines[line], pose, time, p.community);
        let mut finger = Contact { pressed: true, position: Some(vec2(980., 0.)), ..Default::default() };
        p.advance(time, false, std::slice::from_mut(&mut finger));
        assert_eq!(p.stats.bad, 1);
        let effect = p.effects.last().expect("Bad judgement must create an effect");
        assert!(matches!(effect.grade, Grade::Bad));
        assert_eq!(effect.position, note_position);
        assert_ne!(effect.position, line_position);
    }

    #[test]
    fn mirror_and_offsets(){
        let mut p=Play::new(FIXTURE).unwrap();
        p.set_mirror(true);
        let wrong=Contact{position:Some(vec2(200.,400.)),pressed:true,..Default::default()};
        assert!(p.advance(0.99,false,&mut [wrong]).is_empty());
        let right=Contact{position:Some(vec2(620.,400.)),pressed:true,..Default::default()};
        assert_eq!(p.advance(1.,false,&mut [right]),[0]);
        let mut p=Play::new(FIXTURE).unwrap();
        assert!(p.update(1.,true).is_empty());
        assert_eq!(p.update(1.05,true),[0]);
        assert!(Play::new(b"{}").is_err());
    }

    #[test]
    #[ignore="Set PHIRA_CHART_DIRS to installed chart directories"]
    fn installed_community_charts(){
        for dir in std::env::split_paths(&std::env::var_os("PHIRA_CHART_DIRS").expect("PHIRA_CHART_DIRS")){
            let info:serde_json::Value=serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
            let mut play=Play::with_options(&fs::read(dir.join("chart.dat")).unwrap(),
                info["offset"].as_f64().unwrap_or_default() as f32,info["speed_170"].as_bool().unwrap_or_default()).unwrap();
            play.set_community(true);
            assert_eq!(play.notes.len(),info["notes"].as_u64().unwrap() as usize);
            let mut groups=[0usize;3];
            for line in &play.lines{
                if line.ui.is_some(){groups[0]+=1;}
                if line.visuals.text(0.).is_some(){groups[1]+=1;}
                if line.father()>=0{groups[2]+=1;}
            }
            let mut hidden=0;
            for frame in 0..=(play.end_time()*60.).ceil() as usize {
                let time=frame as f32/60.;
                play.update(time,true);
                for p in play.poses(time-play.offset){
                    assert!(p.floor.is_finite()&&p.origin.is_finite()&&p.axis.is_finite());
                    hidden+=usize::from(p.hidden);
                }
            }
            assert_eq!(play.stats().score,1_000_000);
            println!("{}: {} notes, {} decorations, {} lines, {} HUD, {} text, {} children, {} hidden line-frames",
                info["entry"]["name"],play.notes.len(),play.decorations.len(),play.lines.len(),groups[0],groups[1],groups[2],hidden);
        }
    }

    #[test]
    #[ignore="Uses the imported Christmas SP archive"]
    fn christmas_sp_floor_and_hold_geometry(){
        let db=Data::load().unwrap();
        let s=db.songs.iter().find(|s|s.id=="SP.Christmas.0").expect("Christmas SP");
        let p=Play::new(&fs::read(&s.charts[0].path).unwrap()).unwrap();
        assert_eq!(p.notes.len(),177);
        assert_eq!(p.lines.len(),1);
        assert!((p.offset+0.025).abs()<1e-6);
        let floor=|t:f32|p.lines[0].at(t,None).floor;
        let slope=8.5_f64/4.5;
        for frame in 0..=64*120 {
            let t=frame as f32/120.;
            assert!((floor(t)-f64::from(t)*slope).abs()<0.00001,"incorrect floor at {t}");
        }
        let mut holds=0;
        for n in &p.notes{
            assert!((n.floor-f64::from(n.time)*slope).abs()<0.00001);
            let distance=(n.floor-floor(n.time-0.25))*540.*f64::from(n.speed);
            assert!((distance-255.).abs()<0.005,"t={} distance={distance}",n.time);
            if n.kind==Kind::Hold{
                holds+=1;
                let len=(n.tail_floor.unwrap()-n.floor)*540.;
                assert!((len-1020.*f64::from(n.end-n.time)).abs()<0.01);
            }
        }
        assert_eq!(holds,5);
        println!("Christmas SP: 7681 timestamps, 177 notes, {holds} holds, 255 px approach per 0.25 s");
    }

    #[test]
    #[ignore="Reads the local development assets"]
    fn catalog_full(){
        let db=Data::load().unwrap();
        let (mut count,mut total)=(0,0);
        let mut failures=vec![];
        for ch in &db.chapters{
            if ch.image==crate::data::CUSTOM{continue;}
            for suffix in ["","Blur"]{
                let file=format!("assets/ui/{}{suffix}.png",ch.image);
                assert!(Path::new(&file).is_file(),"{file}");
            }
        }
        let mut audios=std::collections::BTreeSet::new();
        for s in &db.songs{
            for img in [&s.cover,&s.thumb,&s.blur]{assert!(Path::new(img).exists(),"{img}");}
            if s.preview_start>0. && s.preview_end>s.preview_start+0.1 {
                let file=File::open(resolve_audio(&s.audio)).unwrap();
                let mut decoder=Decoder::try_from(file).unwrap();
                decoder.try_seek(std::time::Duration::from_secs_f32(s.preview_start))
                    .unwrap_or_else(|e|panic!("{} preview failed {e}",s.id));
                assert!(decoder.next().is_some(),"{} preview out of range",s.id);
            }
            for (charts,track) in std::iter::once((&s.charts,&s.audio)).chain(s.variants.iter().map(|v|(&v.charts,&v.audio))){
                audios.insert(track);
                for c in charts {
                    for path in [c.cover.as_ref(),c.blur.as_ref()].into_iter().flatten(){
                        assert!(Path::new(path).exists(),"{path}");
                    }
                    if let Some(v)=&c.audio {audios.insert(v);}
                    count+=1;
                    let data=fs::read(&c.path).unwrap();
                    let mut engine=match Play::new(&data){
                        Ok(p)=>p,
                        Err(e)=>{failures.push(format!("{}: {e}",c.path));continue;}
                    };
                    if c.notes>0{assert_eq!(engine.stats().total,c.notes,"{}",c.path);}
                    let end=engine.end_time();
                    assert!(end.is_finite() && end<1800.,"{} {end}",c.path);
                    let mut time=0.;
                    while time<=end+0.3 {engine.update(time,true); time+=0.25;}
                    let stats=engine.stats();
                    if stats.perfect!=stats.total||stats.score!=1_000_000 {
                        failures.push(format!("{}: {stats:?}",c.path));
                    }
                    total+=stats.total;
                }
            }
        }
        for file in &audios{
            let f=File::open(resolve_audio(file)).unwrap_or_else(|e|panic!("{file}: {e}"));
            let mut decoder=Decoder::try_from(f).unwrap();
            assert!(decoder.total_duration().is_some(),"{file}");
            assert!(decoder.next().is_some(),"{file}");
        }
        for n in ["Iga_Loop","Iga_Main","Spas_Unlock","Rrharil_Unlock","TimeReverse_Video"]{
            let f=File::open(format!("assets/video/{n}.mp4")).unwrap();
            let mut decoder=Decoder::try_from(f).unwrap_or_else(|e|panic!("{n} {e}"));
            assert!(decoder.next().is_some(),"{n}");
        }
        println!("{} chapters, {} songs, {} files, {} charts, {} notes, {} audio sources",db.chapters.len(),db.songs.len(),db.files.len(),count,total,audios.len());
        assert!(failures.is_empty(),"{failures:?}");
        assert_eq!(count,if Path::new("assets/extra/catalog.json").is_file(){1115}else{1072});
    }
}

