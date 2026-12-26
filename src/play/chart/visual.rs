//! RPE's extended tracks animate the line itself, independently of its
//! notes. Control tracks instead use the note's remaining height as a clock.
use super::*;
use std::borrow::Cow;

#[derive(Default, Deserialize)]
#[serde(rename_all="camelCase")]
pub(super) struct Extended {
    scale_x_events:Option<Vec<RpeEvent>>,
    scale_y_events:Option<Vec<RpeEvent>>,
    incline_events:Option<Vec<RpeEvent>>,
    color_events:Option<Vec<RpeEvent<[f32;3]>>>,
    text_events:Option<Vec<RpeEvent<String>>>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all="camelCase")]
pub(super) struct Controls {
    pos_control:Option<Vec<Point>>,
    y_control:Option<Vec<Point>>,
    size_control:Option<Vec<Point>>,
    alpha_control:Option<Vec<Point>>,
}

#[derive(Deserialize)]
struct Point {
    x:f32,
    #[serde(default="one_i32")]
    easing:i32,
    #[serde(alias="pos",alias="y",alias="size",alias="alpha",default="one_f32")]
    value:f32,
}

fn control(points: Option<Vec<Point>>)->Vec<Event>{
    let mut points=points.unwrap_or_default();
    if points.iter().all(|p|p.value==1.){return Vec::new();}
    points.sort_by(|a,b|a.x.total_cmp(&b.x));
    points.iter().enumerate().map(|(i,a)|{
        let b=points.get(i+1).unwrap_or(a);
        Event{start_time:a.x,end_time:b.x,a:a.value,b:b.value,
            ease:Ease::new(b.easing,0.,1.,&[0.;4],false)}
    }).collect()
}

struct Key<T>{
    start:T,end:T,progress:Event,
}
fn keys<T>(events:Option<Vec<RpeEvent<T>>>,bpms:&[(f64,f64)],factor:f64)->Vec<Key<T>>{
    let mut keys:Vec<_>=events.unwrap_or_default().into_iter().map(|e|{
        let progress=Event{
            start_time:beat_to_sec(bpms,beat_value(&e.start_time),factor) as f32,
            end_time:beat_to_sec(bpms,beat_value(&e.end_time),factor) as f32,
            a:0.,b:1.,ease:e.curve(),
        };
        Key{start:e.start,end:e.end,progress}
    }).collect();
    keys.sort_by(|a,b|a.progress.start_time.total_cmp(&b.progress.start_time));
    keys
}
fn current<T>(keys:&[Key<T>],now:f32)->Option<(&T,&T,f32)>{
    let index=keys.partition_point(|k|k.progress.start_time<=now);
    let key=&keys[index.checked_sub(1)?];
    let t=sample(std::slice::from_ref(&key.progress),now,0.,true);
    Some((&key.start,&key.end,t))
}

#[derive(Default)]
pub(in crate::play) struct Visuals{
    scale_x:Vec<Event>,
    scale_y:Vec<Event>,
    incline:Vec<Event>,
    colors:Vec<Key<[f32;3]>>,
    text:Vec<Key<String>>,
    x:Vec<Event>,
    y:Vec<Event>,
    size:Vec<Event>,
    alpha:Vec<Event>,
}

impl Visuals{
    pub(super) fn new(ext:Option<Extended>,ctrl:Controls,bpms:&[(f64,f64)],factor:f64)->Self{
        let e=ext.unwrap_or_default();
        Self{
            scale_x:rpe_events(e.scale_x_events,bpms,factor,1.),
            scale_y:rpe_events(e.scale_y_events,bpms,factor,1.),
            incline:rpe_events(e.incline_events,bpms,factor,1.),
            colors:keys(e.color_events,bpms,factor),
            text:keys(e.text_events,bpms,factor),
            x:control(ctrl.pos_control),
            y:control(ctrl.y_control),
            size:control(ctrl.size_control),
            alpha:control(ctrl.alpha_control),
        }
    }

    pub fn scale(&self,now:f32)->Vec2{
        vec2(sample(&self.scale_x,now,1.,true),sample(&self.scale_y,now,1.,true))
    }

    pub fn color(&self,now:f32,default:Color)->Color{
        let Some((a,b,t))=current(&self.colors,now) else{return default};
        let channel=|i:usize|((a[i]+(b[i]-a[i])*t)/255.).clamp(0.,1.);
        Color::new(channel(0),channel(1),channel(2),1.)
    }

    pub fn text(&self,now:f32)->Option<Cow<'_,str>>{
        if self.text.is_empty(){return None;}
        let Some((a,b,t))=current(&self.text,now) else{return Some(Cow::Borrowed(""))};
        if let (Some(a),Some(b))=(a.strip_suffix("%P%"),b.strip_suffix("%P%"))
            && let (Ok(a),Ok(b))=(a.parse::<f32>(),b.parse::<f32>()){
                return Some(Cow::Owned(format!("{:.0}",a+(b-a)*t)));
        }
        if t>=1.{return Some(Cow::Borrowed(b));}
        if a==b||t<=0.{return Some(Cow::Borrowed(a));}
        if a.starts_with(b)||b.starts_with(a){
            let longer=if a.len()>b.len(){a}else{b};
            let from=a.chars().count() as f32;
            let count=(from+(b.chars().count() as f32-from)*t).round() as usize;
            let end=longer.char_indices().nth(count).map_or(longer.len(),|(i,_)|i);
            return Some(Cow::Borrowed(&longer[..end]));
        }
        Some(Cow::Borrowed(a))
    }

    pub fn note(&self,height:f32,now:f32)->(f32,f32,f32,f32,f32){
        (sample(&self.x,height,1.,false),sample(&self.y,height,1.,false),
         sample(&self.size,height,1.,false),sample(&self.alpha,height,1.,false),
         sample(&self.incline,now,0.,true).to_radians().sin())
    }
}
