//! Chart block areas ("noise fields"). Native official blocks use screen
//! percentages and second timestamps; rpe-next blocks use the RPE canvas,
//! global beats and separate transform tracks. Both are parsed here and
//! sampled into the same screen-space rectangles for drawing and input.
//! Rendering is the last screen-space pass: it captures the finished frame
//! (background, lines, notes, effects and HUD) and refracts that copy.
use super::{Contact,Play};
use crate::ui::{texture,camera};
use macroquad::{prelude::*, window::miniquad::{BlendFactor, BlendState, BlendValue, Equation}};
use serde::Deserialize;
use std::cell::RefCell;
use std::sync::LazyLock;

fn require(condition:bool,message:&str)->Result<(),String>{
    if condition{Ok(())}else{Err(message.into())}
}

// ---------------------------------------------------------------------------
// Official BlockAreaList (seconds, screen percentages)
// ---------------------------------------------------------------------------

#[derive(Deserialize,Clone,Copy,Debug,Default,PartialEq)]
struct Point { x:f32,y:f32 }
impl Point {
    fn v(self)->Vec2{vec2(self.x,self.y)}
    /// Screen percentage in the current canvas' y-up pixel space (origin at
    /// the canvas bottom-left). Official percentages follow the full screen,
    /// so non-16:9 windows enlarge the noise field with the canvas.
    fn px(self,canvas:Rect)->Vec2{vec2(self.x*canvas.w,self.y*canvas.h)}
}

#[derive(Deserialize,Debug,Clone,Copy)]
#[serde(rename_all="camelCase")]
struct NativeRotate {
    anchor:Point,
    time:f32,
    #[serde(default)] ease_type:i32,
    #[serde(default)] rotation:f32,
}

#[derive(Deserialize,Debug,Clone,Copy)]
#[serde(rename_all="camelCase")]
struct NativeMove {
    #[serde(alias="scale")] end_position:Point,
    time:f32,
    #[serde(default)] ease_type_x:i32,
    #[serde(default)] ease_type_y:i32,
}

#[derive(Deserialize,Debug,Clone,Copy)]
#[serde(rename_all="camelCase")]
struct NativeScale {
    anchor:Point,
    time:f32,
    #[serde(default)] ease_type_x:i32,
    #[serde(default)] ease_type_y:i32,
    #[serde(alias="endPosition")] scale:Point,
}

#[derive(Deserialize,Clone)]
#[serde(rename_all="camelCase")]
pub(super) struct Area {
    top_right_percentage:Point,
    bottom_left_percentage:Point,
    #[serde(default)] appear_time:f32,
    #[serde(default)] enable_time:f32,
    #[serde(default)] disable_time:f32,
    #[serde(default)] disappear_time:f32,
    #[serde(default)] is_subtract:bool,
    #[serde(default)] rotate_events:Vec<NativeRotate>,
    #[serde(default)] move_events:Vec<NativeMove>,
    #[serde(default)] scale_events:Vec<NativeScale>,
}

/// The native engine looks easing up in a 101-sample table and interpolates
/// between neighbouring samples. Type numbers are unrelated to RPE easing.
static EASE: LazyLock<[[f32;101];15]> = LazyLock::new(||std::array::from_fn(|kind| {
    std::array::from_fn(|i|{
        let t=i as f32/100.;
        match kind {
            0=>t,13=>0.,14=>1.,
            _=>{
                let n=2+(kind as i32-1)/3;
                match kind%3{
                    1=>t.powi(n),
                    2=>1.-(1.-t).powi(n),
                    _ if t<0.5=>0.5*(t*2.).powi(n),
                    _=>1.-0.5*(2.-2.*t).powi(n),
                }
            }
        }
    })
}));
fn ease(kind:i32,t:f32)->f32{
    let x=t.clamp(0.,1.)*100.;
    let i=(x as usize).min(99);
    let row=&EASE[if (0..=14).contains(&kind){kind as usize}else{0}];
    row[i]+(row[i+1]-row[i])*(x-i as f32)
}

/// `last index whose time <= t`, as in the official FindCurrentEventIndex.
fn last_index<T>(events:&[T],t:f32,time:impl Fn(&T)->f32)->Option<usize>{
    events.partition_point(|k|time(k)<=t).checked_sub(1)
}
fn norm(cur:f32,next:f32,t:f32)->f32{
    if next<=cur{1.}else{(t-cur)/(next-cur)}
}

#[derive(Clone, Copy, PartialEq,Eq,PartialOrd,Ord,Debug)]
enum Phase { Disabled,Ready,Active }

#[derive(Clone,Copy)]
struct Block{
    center:Vec2,half:Vec2,axis:Vec2,angle:f32,
    phase:Phase,opacity:f32,subtract:bool,
    /// rpe-next inversion has its own option; native blocks always use odd
    /// inversion counts. Keeping the groups apart lets both rules coexist.
    next:bool,
}
impl Block {
    fn contains(&self,p:Vec2)->bool{
        let delta=p-self.center;
        delta.dot(self.axis).abs()<=self.half.x && delta.perp_dot(self.axis).abs()<=self.half.y
    }
    fn paint(&self,color:Color){
        draw_rectangle_ex(self.center.x,self.center.y,2.*self.half.x,2.*self.half.y,
            DrawRectangleParams{color,rotation:self.angle,offset:vec2(0.5,0.5)});
    }
}

fn scale_div(next:f32,current:f32)->f32{
    // The official SafeDiv treats a zero denominator as a ratio of one.
    if current.abs()<f32::from_bits(8){1.}else{next/current}
}
fn scale_center(center:Vec2,anchor:Vec2,next:Vec2,current:Vec2)->Vec2{
    anchor+vec2(scale_div(next.x,current.x),scale_div(next.y,current.y))*(center-anchor)
}
fn rotate_center(center:Vec2,anchor:Vec2,delta:f32)->Vec2{
    anchor+Vec2::from_angle(delta.to_radians()).rotate(center-anchor)
}

impl Area{
    fn scale_at(&self,t:f32)->Vec2{
        let ev=&self.scale_events;
        if ev.is_empty(){return Vec2::ONE;}
        match last_index(ev,t,|e|e.time){
            None=>Vec2::ONE,
            Some(i) if i+1>=ev.len()=>ev[i].scale.v(),
            Some(i)=>{
                let cur=&ev[i];let next=&ev[i+1];
                let p=norm(cur.time,next.time,t);
                let px=ease(cur.ease_type_x,p);
                let py=ease(cur.ease_type_y,p);
                vec2(cur.scale.x+px*(next.scale.x-cur.scale.x),cur.scale.y+py*(next.scale.y-cur.scale.y))
            }
        }
    }
    fn rotation_at(&self,t:f32)->f32{
        let ev=&self.rotate_events;
        if ev.is_empty(){return 0.;}
        match last_index(ev,t,|e|e.time){
            None=>0.,
            Some(i) if i+1>=ev.len()=>ev[i].rotation,
            Some(i)=>{
                let cur=&ev[i];let next=&ev[i+1];
                let p=ease(cur.ease_type,norm(cur.time,next.time,t));
                cur.rotation+p*(next.rotation-cur.rotation)
            }
        }
    }
    /// Absolute movement target in playfield pixels; before the first event
    /// there is no movement, after the last event the final target is held.
    fn move_center(&self,t:f32,canvas:Rect)->Option<Vec2>{
        let ev=&self.move_events;
        let i=last_index(ev,t,|e|e.time)?;
        let cur=&ev[i];
        let point=match ev.get(i+1){
            Some(next)=>{
                let p=norm(cur.time,next.time,t);
                let px=ease(cur.ease_type_x,p);
                let py=ease(cur.ease_type_y,p);
                Point{
                    x:cur.end_position.x+px*(next.end_position.x-cur.end_position.x),
                    y:cur.end_position.y+py*(next.end_position.y-cur.end_position.y),
                }
            }
            None=>cur.end_position,
        };
        Some(point.px(canvas))
    }
    /// Resolve the official transform: completed anchor deltas are replayed,
    /// the current segment's interpolated delta is applied, and only then the
    /// absolute movement offset from the original centre is added.
    fn transform(&self,t:f32,canvas:Rect)->(Vec2,Vec2,f32){
        let bl=self.bottom_left_percentage.px(canvas);
        let tr=self.top_right_percentage.px(canvas);
        let base_size=tr-bl;
        let base=(bl+tr)*0.5;
        let scale=self.scale_at(t);
        let rotation=self.rotation_at(t);
        let mut center=base;
        if let Some(i)=last_index(&self.scale_events,t,|e|e.time){
            for k in 0..i{
                let cur=&self.scale_events[k];
                center=scale_center(center,cur.anchor.px(canvas),self.scale_events[k+1].scale.v(),cur.scale.v());
            }
            if i+1<self.scale_events.len(){
                let cur=&self.scale_events[i];
                center=scale_center(center,cur.anchor.px(canvas),scale,cur.scale.v());
            }
        }
        if let Some(i)=last_index(&self.rotate_events,t,|e|e.time){
            for k in 0..i{
                let cur=&self.rotate_events[k];
                center=rotate_center(center,cur.anchor.px(canvas),self.rotate_events[k+1].rotation-cur.rotation);
            }
            if i+1<self.rotate_events.len(){
                let cur=&self.rotate_events[i];
                center=rotate_center(center,cur.anchor.px(canvas),rotation-cur.rotation);
            }
        }
        if let Some(m)=self.move_center(t,canvas){center+=m-base;}
        let half=vec2((base_size.x*scale.x).abs(),(base_size.y*scale.y).abs())*0.5;
        (center,half,rotation)
    }
    fn at(&self,t:f32,mirror:bool,canvas:Rect)->Option<Block>{
        if t<self.appear_time || t>=self.disappear_time{return None;}
        let phase=if t>=self.enable_time && t<self.disable_time {Phase::Active}
            else if t>=self.enable_time-0.5 && t<self.enable_time {Phase::Ready}
            else{Phase::Disabled};
        // Disabled blocks fade in over 0.5 s unless the area was already
        // active when it appeared (the native InitialDisabledBlockShow rule).
        let fades_in=!(self.appear_time>=self.enable_time && self.appear_time<self.disable_time);
        let opacity=if phase==Phase::Active || !fades_in{1.}
            else{((t-self.appear_time)*2.).clamp(0.,1.)};
        let (mut center,half,mut angle)=self.transform(t,canvas);
        if half.x==0. || half.y==0.{return None;}
        center.y=canvas.h-center.y;
        center+=canvas.point();
        angle=-angle.to_radians();
        if mirror{center.x=2.*canvas.x+canvas.w-center.x;angle=-angle;}
        let axis=Vec2::from_angle(angle);
        let limit=axis.abs()*half.x+axis.perp().abs()*half.y;
        let max=vec2(canvas.right(),canvas.bottom());
        if center.x+limit.x<canvas.x || center.y+limit.y<canvas.y
            || center.x-limit.x>max.x || center.y-limit.y>max.y{return None;}
        Some(Block{center,half,axis,angle,phase,opacity,subtract:self.is_subtract,next:false})
    }
}

// ---------------------------------------------------------------------------
// rpe-next v220 BlockAreaList (global beats, 1350x900 canvas units)
// ---------------------------------------------------------------------------

const NEXT_EPS:f64=1e-9;
#[cfg(test)] const NEXT_UNIT:f64=2./1350.;

#[derive(Deserialize,Clone,Copy,Debug)]
struct NextPosition { x:f64,y:f64 }

#[derive(Deserialize,Clone,Copy,Debug)]
struct Beat([i64;3]);
impl Beat{
    fn value(self)->Result<f64,String>{
        require(self.0[2]>0 && self.0.iter().all(|v|v.unsigned_abs()<=9_007_199_254_740_991),"invalid beat fraction")?;
        Ok(self.0[0] as f64+self.0[1] as f64/self.0[2] as f64)
    }
}

/// Separate tempo map for next blocks: f64 precision, global BPMs only (no
/// judge-line bpmfactor and no audio offset).
pub(super) struct Tempo(Vec<(f64,f64,f64)>);
impl Tempo{
    pub(super) fn new(entries:impl IntoIterator<Item=(f64,f64)>)->Result<Self,String>{
        let mut entries:Vec<_>=entries.into_iter().collect();
        require(!entries.is_empty(),"empty BPMList")?;
        require(entries.iter().all(|(beat,bpm)|beat.is_finite()&&bpm.is_finite()&&*bpm>0.),"invalid BPMList")?;
        entries.sort_by(|a,b|a.0.total_cmp(&b.0));
        let mut result=Vec::with_capacity(entries.len());
        let mut seconds=entries[0].0*60./entries[0].1;
        for (i,&(beat,bpm)) in entries.iter().enumerate(){
            if i!=0{seconds+=(beat-entries[i-1].0)*60./entries[i-1].1;}
            result.push((beat,bpm,seconds));
        }
        Ok(Self(result))
    }
    fn seconds(&self,beat:f64)->f64{
        let i=self.0.partition_point(|e|e.0<=beat).saturating_sub(1);
        let (b,bpm,sec)=self.0[i];
        sec+(beat-b)*60./bpm
    }
    fn time(&self,beat:Beat)->Result<f64,String>{Ok(self.seconds(beat.value()?))}
}

fn next_one()->f64{1.}
fn next_linear()->u8{1}
fn next_points()->[f64;4]{[0.,0.,1.,1.]}

#[derive(Clone,Copy,Default,Deserialize)]
#[serde(untagged)]
enum Flag{
    #[default] Absent,
    Bool(bool),
    Number(u8),
}
impl Flag{
    fn get(self)->Result<bool,String>{
        match self{
            Self::Absent=>Ok(false),
            Self::Bool(v)=>Ok(v),
            Self::Number(v)=>{
                require(v<=1,"flag must be 0/1 or boolean")?;
                Ok(v==1)
            }
        }
    }
}

#[derive(Clone,Copy,Default,Deserialize)]
#[serde(untagged)]
enum Ready{
    #[default] Absent,
    Bool(bool),
    Seconds(f64),
}
impl Ready{
    fn seconds(self)->f64{
        match self{
            Self::Absent|Self::Bool(true)=>0.5,
            Self::Bool(false)=>0.,
            Self::Seconds(v)=>(v.max(0.)*1000.).round()/1000.,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct NextEvent{
    start_time:Beat,
    end_time:Beat,
    start:f64,
    end:f64,
    #[serde(default="next_linear")] easing_type:u8,
    #[serde(default)] easing_left:f64,
    #[serde(default="next_one")] easing_right:f64,
    #[serde(default)] bezier:Flag,
    #[serde(default="next_points")] bezier_points:[f64;4],
    #[serde(default)] inst:Flag,
    anchor:Option<NextPosition>,
    transform_start:Option<f64>,
    transform_end:Option<f64>,
    #[serde(default)] transform_step:bool,
}

#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct NextInterval{
    start_time:Beat,
    end_time:Beat,
    #[serde(default)] ready_flash:Ready,
}

#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
pub(super) struct NextAreaData{
    bottom_left:NextPosition,
    top_right:NextPosition,
    appear_time:Beat,
    disappear_time:Beat,
    #[serde(default)] is_invert:bool,
    #[serde(default)] active_intervals:Vec<NextInterval>,
    #[serde(default)] move_x_events:Vec<NextEvent>,
    #[serde(default)] move_y_events:Vec<NextEvent>,
    #[serde(default)] rotate_events:Vec<NextEvent>,
    #[serde(default)] scale_x_events:Vec<NextEvent>,
    #[serde(default)] scale_y_events:Vec<NextEvent>,
}

#[derive(Clone,Copy,Debug)]
struct Affine{a:f64,b:f64,tx:f64,c:f64,d:f64,ty:f64}
impl Affine{
    const IDENTITY:Self=Self{a:1.,b:0.,tx:0.,c:0.,d:1.,ty:0.};
    fn apply(self,p:(f64,f64))->(f64,f64){
        (self.a*p.0+self.b*p.1+self.tx,self.c*p.0+self.d*p.1+self.ty)
    }
    fn mul(self,o:Self)->Self{
        Self{
            a:self.a*o.a+self.b*o.c,b:self.a*o.b+self.b*o.d,tx:self.a*o.tx+self.b*o.ty+self.tx,
            c:self.c*o.a+self.d*o.c,d:self.c*o.b+self.d*o.d,ty:self.c*o.tx+self.d*o.ty+self.ty,
        }
    }
}

#[derive(Clone,Copy)]
enum Axis{ Move,X,Y,Rotate }
impl Axis{
    fn anchored(self)->bool{!matches!(self,Self::Move)}
    fn relative(self,from:f64,to:f64,anchor:NextPosition)->Affine{
        match self{
            Self::Move=>Affine::IDENTITY,
            Self::Rotate=>{
                let (sin,cos)=(to-from).to_radians().sin_cos();
                Affine{
                    a:cos,b:sin,tx:anchor.x-cos*anchor.x-sin*anchor.y,
                    c:-sin,d:cos,ty:anchor.y+sin*anchor.x-cos*anchor.y,
                }
            }
            _=>{
                let ratio=to/from;
                let scale=if from==0.||!ratio.is_finite(){1.}else{ratio};
                if matches!(self,Self::Y){
                    Affine{a:1.,b:0.,tx:0.,c:0.,d:scale,ty:anchor.y*(1.-scale)}
                }else{
                    Affine{a:scale,b:0.,tx:anchor.x*(1.-scale),c:0.,d:1.,ty:0.}
                }
            }
        }
    }
}

struct TimedNextEvent{data:NextEvent,start:f64,end:f64,prefix:Affine}

struct NextTrack{
    events:Vec<TimedNextEvent>,
    axis:Axis,
    fallback:f64,
}
impl NextTrack{
    fn new(events:Vec<NextEvent>,axis:Axis,fallback:f64,center:NextPosition,tempo:&Tempo)->Result<Self,String>{
        let mut result=Self{events:Vec::with_capacity(events.len()),axis,fallback};
        for data in events{
            let start=tempo.time(data.start_time)?;
            let end=tempo.time(data.end_time)?;
            require(start<=end,"event starts after its end")?;
            require(data.start.is_finite()&&data.end.is_finite(),"non-finite event value")?;
            require((1..=29).contains(&data.easing_type),"easingType must be 1..29")?;
            require(data.easing_left>=0.&&data.easing_right<=1.&&data.easing_left<data.easing_right,"invalid easing bounds")?;
            require(!data.inst.get()? || data.start==data.end,"inst requires equal start/end values")?;
            if data.bezier.get()?{
                let [x1,_,x2,_]=data.bezier_points;
                require(data.bezier_points.iter().all(|v|v.is_finite())
                    &&(0. ..=1.).contains(&x1)&&(0. ..=1.).contains(&x2),"invalid bezierPoints")?;
            }
            if axis.anchored(){
                let a=data.anchor.ok_or("missing transform anchor")?;
                require(a.x.is_finite()&&a.y.is_finite(),"invalid anchor")?;
            }else{
                require(data.transform_start.is_none()&&data.transform_end.is_none()&&!data.transform_step,"transform metadata on movement track")?;
            }
            require(data.transform_start.into_iter().chain(data.transform_end).all(|v|v.is_finite()),"invalid transform reference")?;
            require(!data.transform_step || start==end,"transformStep requires zero duration")?;
            result.events.push(TimedNextEvent{data,start,end,prefix:Affine::IDENTITY});
        }
        // Stable sorting preserves the order of instantaneous cumulative steps.
        result.events.sort_by(|a,b|a.start.total_cmp(&b.start));
        for i in 1..result.events.len(){
            let (before,after)=result.events.split_at_mut(i);
            let prev=&before[i-1];
            let next=&mut after[0];
            let chain=axis.anchored()&&prev.start==next.start&&prev.start==prev.end&&prev.data.transform_step;
            require(next.start>=prev.end&&(next.start!=prev.start||chain),"overlapping events")?;
            if axis.anchored(){
                let anchor=prev.data.anchor.unwrap_or(center);
                let from=prev.data.transform_start.unwrap_or(prev.data.start);
                let end=prev.data.transform_end.unwrap_or(prev.data.end);
                let next_from=next.data.transform_start.unwrap_or(next.data.start);
                next.prefix=axis.relative(end,next_from,anchor).mul(axis.relative(from,end,anchor)).mul(prev.prefix);
            }
        }
        Ok(result)
    }
    fn sample(&self,time:f64)->(f64,Option<&TimedNextEvent>){
        let n=self.events.partition_point(|e|e.start<=time+NEXT_EPS);
        if n==0{return (self.fallback,None);}
        let entry=&self.events[n-1];
        let e=&entry.data;
        if e.start==e.end{return (e.start,Some(entry));}
        let p=if entry.end==entry.start{1.}
            else{((time-entry.start)/(entry.end-entry.start)).clamp(0.,1.)};
        let eased=if e.bezier.get().unwrap(){
            // Solve x(t), not y(progress); bezier control point keys are not quantized.
            let [x1,y1,x2,y2]=e.bezier_points;
            let component=|t:f64,a:f64,b:f64|3.*t*(1.-t).powi(2)*a+3.*t*t*(1.-t)*b+t.powi(3);
            let (mut lo,mut hi)=(0.,1.);
            for _ in 0..40{
                let mid=(lo+hi)/2.;
                if component(mid,x1,x2)<p{lo=mid;}else{hi=mid;}
            }
            component((lo+hi)/2.,y1,y2)
        }else{
            let f=|v:f64|next_curve(e.easing_type,v);
            let base=f(e.easing_left);
            let range=f(e.easing_right)-base;
            if range.abs()<1e-12{p}else{(f(e.easing_left+(e.easing_right-e.easing_left)*p)-base)/range}
        };
        (e.start+(e.end-e.start)*eased,Some(entry))
    }
    fn transform(&self,point:(f64,f64),sample:(f64,Option<&TimedNextEvent>),center:NextPosition)->(f64,f64){
        if let Some(e)=sample.1{
            self.axis
                .relative(e.data.transform_start.unwrap_or(e.data.start),sample.0,e.data.anchor.unwrap_or(center))
                .mul(e.prefix)
                .apply(point)
        }else{point}
    }
}

/// Standard easing equations evaluated in f64. These are the rpe-next event
/// easings (1..=29), not the judge-line tween tables.
fn next_curve(id:u8,p:f64)->f64{
    use std::f64::consts::PI;
    let (family,direction):(i32,i32)=match id{
        1=>return p,
        2=>(1,1),3=>(1,0),4=>(2,1),5=>(2,0),6=>(1,2),7=>(2,2),
        8=>(3,1),9=>(3,0),10=>(4,1),11=>(4,0),12=>(3,2),13=>(4,2),
        14=>(5,1),15=>(5,0),16=>(6,1),17=>(6,0),18=>(7,1),19=>(7,0),
        20=>(8,1),21=>(8,0),22=>(7,2),23=>(8,2),24=>(9,1),25=>(9,0),
        26=>(10,1),27=>(10,0),28=>(10,2),29=>(9,2),
        _=>return p,
    };
    let bounce_out=|x:f64|{
        let (shift,offset)=if x<4./11.{(0.,0.)}
            else if x<8./11.{(6./11.,0.75)}
            else if x<10./11.{(9./11.,0.9375)}
            else{(21./22.,0.984375)};
        121./16.*(x-shift).powi(2)+offset
    };
    let inside=|x:f64|match family{
        1=>1.-(x*PI/2.).cos(),
        2..=5=>x.powi(family),
        6=>if x==0.{0.}else{2_f64.powf(10.*(x-1.))},
        7=>1.-(1.-x*x).abs().sqrt(),
        8=>x*x*((1.70158+1.)*x-1.70158),
        9=>if x==0.||x==1.{x}else{-2_f64.powf(10.*x-10.)*((10.*x-10.75)*2.*PI/3.).sin()},
        10=>1.-bounce_out(1.-x),
        _=>x,
    };
    match direction{
        0=>inside(p),
        1=>1.-inside(1.-p),
        _ if family==8=>{
            let k=1.70158*1.525;
            if p<0.5{let x=2.*p;x*x*((k+1.)*x-k)/2.}
            else{let x=2.*p-2.;(x*x*((k+1.)*x+k)+2.)/2.}
        }
        _ if family==9=>{
            if p==0.||p==1.{p}else{
                let wave=((20.*p-11.125)*2.*PI/4.5).sin()/2.;
                if p<0.5{-2_f64.powf(20.*p-10.)*wave}
                else{2_f64.powf(10.-20.*p)*wave+1.}
            }
        }
        _=>{
            if p<0.5{inside(2.*p)/2.}else{1.-inside(2.-2.*p)/2.}
        }
    }
}

pub(super) struct NextArea{
    center:NextPosition,
    half:NextPosition,
    appear:f64,
    disappear:f64,
    intervals:Vec<(f64,f64,f64)>, // start, end, readyFlash seconds
    invert:bool,
    tracks:[NextTrack;5], // moveX, moveY, rotate, scaleX, scaleY
}

impl NextArea{
    pub(super) fn new(data:NextAreaData,tempo:&Tempo)->Result<Self,String>{
        let center=NextPosition{
            x:(data.bottom_left.x+data.top_right.x)/2.,
            y:(data.bottom_left.y+data.top_right.y)/2.,
        };
        let half=NextPosition{
            x:(data.top_right.x-data.bottom_left.x).abs()/2.,
            y:(data.top_right.y-data.bottom_left.y).abs()/2.,
        };
        require([center.x,center.y,half.x,half.y].iter().all(|v|v.is_finite()),"invalid rectangle")?;
        let appear=tempo.time(data.appear_time)?;
        let disappear=tempo.time(data.disappear_time)?;
        require(appear<=disappear,"appearTime is after disappearTime")?;
        let mut raw=Vec::new();
        for i in data.active_intervals{
            let start=tempo.time(i.start_time)?;
            let end=tempo.time(i.end_time)?;
            require(start<=end,"invalid active interval")?;
            if start<end{raw.push((start,end,i.ready_flash.seconds()));}
        }
        raw.sort_by(|a,b|a.0.total_cmp(&b.0));
        require(raw.windows(2).all(|w|w[0].1<=w[1].0),"overlapping active intervals")?;
        let intervals=raw.into_iter()
            .map(|(a,b,r)|(a.max(appear),b.min(disappear),r))
            .filter(|(a,b,_)|a<b)
            .collect();
        let track=|events,axis,fallback,name:&str|{
            NextTrack::new(events,axis,fallback,center,tempo).map_err(|e|format!("{name}: {e}"))
        };
        let tracks=[
            track(data.move_x_events,Axis::Move,center.x,"moveXEvents")?,
            track(data.move_y_events,Axis::Move,center.y,"moveYEvents")?,
            track(data.rotate_events,Axis::Rotate,0.,"rotateEvents")?,
            track(data.scale_x_events,Axis::X,1.,"scaleXEvents")?,
            track(data.scale_y_events,Axis::Y,1.,"scaleYEvents")?,
        ];
        Ok(Self{center,half,appear,disappear,intervals,invert:data.is_invert,tracks})
    }
    fn sample(&self,time:f64,mirror:bool,canvas:Rect)->Option<(Block,f32)>{
        if time+NEXT_EPS<self.appear || time+NEXT_EPS>=self.disappear{return None;}
        let n=self.intervals.partition_point(|i|i.0<=time+NEXT_EPS);
        let active=n!=0 && time+NEXT_EPS<self.intervals[n-1].1;
        let next=self.intervals.get(n);
        let ready=!active && next.is_some_and(|&(a,_,r)|r>0. && time+NEXT_EPS>=a-r);
        let mix=if active{1.}
            else if ready{
                let &(a,_,r)=next.unwrap();
                ((1.+(((time-a+r)/r).clamp(0.,1.)*std::f64::consts::PI*6.).cos())/2.) as f32
            }else{0.};
        let values=self.tracks.each_ref().map(|tr|tr.sample(time));
        let mut p=(self.center.x,self.center.y);
        for i in [3,4,2]{p=self.tracks[i].transform(p,values[i],self.center);}
        p.0+=values[0].0-self.center.x;
        p.1+=values[1].0-self.center.y;
        let half_x=(self.half.x*values[3].0).abs()/1350.*canvas.w as f64;
        let half_y=(self.half.y*values[4].0).abs()/900.*canvas.h as f64;
        if half_x==0.||half_y==0.{return None;}
        // Canvas (X right, Y up) fills the current logical playfield.
        let center=vec2(
            canvas.x+(p.0/1350.+0.5) as f32*canvas.w,
            canvas.y+(0.5-p.1/900.) as f32*canvas.h,
        );
        let half=vec2(half_x as f32,half_y as f32);
        let mut angle=values[2].0.to_radians() as f32;
        let mut center=center;
        if mirror{center.x=2.*canvas.x+canvas.w-center.x;angle=-angle;}
        let phase=if active{Phase::Active}else if ready{Phase::Ready}else{Phase::Disabled};
        Some((Block{
            center,half,axis:Vec2::from_angle(angle),angle,phase,opacity:1.,subtract:self.invert,next:true,
        },mix))
    }
}

// ---------------------------------------------------------------------------
// Parsing entry points shared with chart.rs
// ---------------------------------------------------------------------------

fn strip_bom(bytes:&[u8])->&[u8]{bytes.strip_prefix(&[0xef,0xbb,0xbf]).unwrap_or(bytes)}

pub(super) struct Parsed{
    pub(super) native:Vec<Area>,
    pub(super) next:Vec<NextArea>,
}

pub(super) fn parse_native(list:Vec<serde_json::Value>)->Result<Vec<Area>,String>{
    let mut areas=Vec::with_capacity(list.len());
    for (i,value) in list.into_iter().enumerate(){
        let area=serde_json::from_value::<Area>(value)
            .map_err(|e|format!("blockAreaList[{i}]: {e}"))?;
        areas.push(area);
    }
    Ok(areas)
}

/// Embedded RPE block lists contain either official percentage areas or
/// rpe-next canvas areas. The rectangle field names disambiguate them; an
/// unknown or ambiguous entry is an error, never silently dropped.
pub(super) fn parse_embedded(list:Vec<serde_json::Value>,bpms:&[(f64,f64)])->Result<Parsed,String>{
    let mut native=Vec::new();
    let mut next=Vec::new();
    let mut tempo=None::<Tempo>;
    for (i,value) in list.into_iter().enumerate(){
        let parsed=(||->Result<(),String>{
            let is_next=value.get("bottomLeft").is_some()||value.get("topRight").is_some();
            let is_native=value.get("bottomLeftPercentage").is_some()||value.get("topRightPercentage").is_some();
            require(is_next!=is_native,"unknown or ambiguous block-area schema")?;
            if is_next{
                if tempo.is_none(){
                    tempo=Some(Tempo::new(bpms.iter().copied())?);
                }
                let data:NextAreaData=serde_json::from_value(value).map_err(|e|e.to_string())?;
                next.push(NextArea::new(data,tempo.as_ref().unwrap())?);
            }else{
                let area:Area=serde_json::from_value(value).map_err(|e|e.to_string())?;
                native.push(area);
            }
            Ok(())
        })();
        parsed.map_err(|e|format!("blockAreaList[{i}]: {e}"))?;
    }
    Ok(Parsed{native,next})
}

#[derive(Deserialize)]
struct BlockAreaDocument{
    #[serde(rename="blockAreaList",alias="BlockAreaList")]
    areas:Vec<serde_json::Value>,
}

/// Official sidecar files always contain native percentage areas in seconds.
pub(super) fn parse_sidecar(bytes:&[u8])->Result<Vec<Area>,String>{
    let doc=serde_json::from_slice::<BlockAreaDocument>(strip_bom(bytes)).map_err(|e|e.to_string())?;
    parse_native(doc.areas)
}

fn is_sidecar_name(name:&str)->bool{
    let name=name.to_ascii_lowercase();
    name=="blockarealist.json"||name.ends_with(".blockarealist.json")
}

/// Choose the block list belonging to a chart. A chart-specific
/// `<chart>.blockAreaList.json` wins over a shared `blockAreaList.json`; when
/// neither name matches, a single exported file is accepted. Ambiguous sets
/// are rejected instead of picking one arbitrarily.
fn choose_sidecar(mut files:Vec<String>,stem:Option<&str>)->Result<Option<String>,String>{
    let by_name=|files:&[String],expected:&str|->Vec<String>{
        files.iter().filter(|p|{
            std::path::Path::new(p).file_name()
                .is_some_and(|n|n.to_string_lossy().eq_ignore_ascii_case(expected))
        }).cloned().collect()
    };
    let named=stem.map(|s|format!("{s}.blockAreaList.json"));
    for expected in named.iter().map(String::as_str).chain(std::iter::once("blockAreaList.json")){
        let matches=by_name(&files,expected);
        match matches.len(){
            1=>return Ok(Some(matches[0].clone())),
            0=>{}
            _=>return Err(format!("Multiple blockAreaList files match {expected}: {matches:?}")),
        }
    }
    files.sort();
    match files.len(){
        0=>Ok(None),
        1=>Ok(Some(files.remove(0))),
        _=>Err(format!("Multiple blockAreaList files found; name the file <chart-name>.blockAreaList.json: {files:?}")),
    }
}

/// Locate the official external block list next to a chart file. Only files
/// in the chart's own directory are considered.
pub(super) fn find_sidecar(chart_path:&str)->Result<Option<String>,String>{
    let path=std::path::Path::new(chart_path);
    let dir=path.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or_else(||std::path::Path::new("."));
    let stem=path.file_stem().and_then(|s|s.to_str());
    let files=std::fs::read_dir(dir)
        .map_err(|e|format!("Cannot list blockAreaList files in {}: {e}",dir.display()))?
        .flatten()
        .filter_map(|entry|entry.file_name().into_string().ok())
        .filter(|name|is_sidecar_name(name))
        .map(|name|dir.join(name).to_string_lossy().into_owned())
        .collect();
    choose_sidecar(files,stem)
}

// ---------------------------------------------------------------------------
// Frame state: visibility, touch blocking, cached rectangles
// ---------------------------------------------------------------------------

#[derive(Default)]
pub(super) struct Field {
    areas:Vec<Area>,
    next:Vec<NextArea>,
    next_single_inversion:bool,
    // Prefix maxima allow seeking in both directions without a time-sized
    // allocation, even for the 14k rectangles in HATE AT.
    ends:Vec<f32>,
    visible:Vec<Block>,
    caught:Vec<(u64,Vec2)>,
    time:f32,
}

impl Field {
    pub(super) fn new(areas:Vec<Area>)->Self{Self::from_parts(areas,Vec::new(),false)}
    pub(super) fn from_parts(mut areas:Vec<Area>,next:Vec<NextArea>,single_inversion:bool)->Self{
        areas.retain(|a|a.disappear_time>a.appear_time);
        areas.sort_by(|a,b|a.appear_time.total_cmp(&b.appear_time));
        let mut end=f32::NEG_INFINITY;
        let ends=areas.iter_mut().map(|a|{
            a.move_events.sort_by(|a,b|a.time.total_cmp(&b.time));
            a.scale_events.sort_by(|a,b|a.time.total_cmp(&b.time));
            a.rotate_events.sort_by(|a,b|a.time.total_cmp(&b.time));
            end=end.max(a.disappear_time);end
        }).collect();
        Self{areas,next,next_single_inversion:single_inversion,ends,..Default::default()}
    }
    fn native_blocked(&self,p:Vec2)->bool{
        let mut normal=false;
        let mut inverse=false;
        for block in self.visible.iter().filter(|b|!b.next&&b.phase==Phase::Active){
            if block.contains(p){
                if block.subtract{inverse=!inverse;}else{normal=true;}
            }
        }
        normal^inverse
    }
    fn next_blocked(&self,p:Vec2)->bool{
        let mut normal=false;
        let mut inverse=0u32;
        for block in self.visible.iter().filter(|b|b.next&&b.phase==Phase::Active){
            if block.contains(p){
                if block.subtract{inverse+=1;}else{normal=true;}
            }
        }
        normal ^ if self.next_single_inversion{inverse==1}else{inverse%2==1}
    }
    fn blocked(&self,p:Vec2)->bool{self.native_blocked(p)||self.next_blocked(p)}
    pub(super) fn update(&mut self,t:f32,mirror:bool,contacts:&mut Vec<Contact>,canvas:Rect){
        if self.areas.is_empty()&&self.next.is_empty(){return;}
        self.time=t;
        self.visible.clear();
        if !self.areas.is_empty(){
            let first=self.ends.partition_point(|&end|end<=t);
            let last=self.areas.partition_point(|a|a.appear_time<=t);
            self.visible.extend(self.areas[first..last].iter().filter_map(|a|a.at(t,mirror,canvas)));
        }
        self.visible.extend(self.next.iter().filter_map(|a|a.sample(t as f64,mirror,canvas).map(|(b,_)|b)));
        self.visible.sort_unstable_by_key(|b|(b.subtract,b.phase));
        self.caught.retain(|(id,_)|contacts.iter().any(|c|c.position.is_some()&&c.id==*id&&!c.pressed));
        contacts.retain(|c|{
            let Some(p)=c.position else{return true;};
            if let Some((_,prev))=self.caught.iter_mut().find(|(id,_)|*id==c.id){
                *prev=p;
            }else if self.blocked(p){
                self.caught.push((c.id,p));
            }else{return true;}
            false
        });
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

const VERTEX:&str=r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
uniform mat4 Model;
uniform mat4 Projection;
varying highp vec2 uv;
varying lowp vec4 tint;
void main(){
    uv=texcoord;
    tint=color0/255.0;
    gl_Position=Projection*Model*vec4(position,1.0);
}"#;
const MASK:&str=r#"#version 100
precision mediump float;
varying lowp vec4 tint;
void main(){gl_FragColor=tint;}"#;

struct Renderer{
    mask:RenderTarget,
    material:Option<Material>,
    subtract:Option<Material>,
    /// Full-window copy of the frame captured just before the noise overlay.
    snapshot:RefCell<Option<RenderTarget>>,
}

impl Renderer {
    fn new()->Self{
        let mask=render_target(800,450);
        mask.texture.set_filter(FilterMode::Linear);
        let material=load_material(ShaderSource::Glsl{vertex:VERTEX,fragment:include_str!("noise.glsl")}, MaterialParams{
            pipeline_params:PipelineParams{
                color_blend:Some(BlendState::new(Equation::Add,BlendFactor::Value(BlendValue::SourceAlpha),BlendFactor::OneMinusValue(BlendValue::SourceAlpha))),
                alpha_blend:Some(BlendState::new(Equation::Add,BlendFactor::One,BlendFactor::OneMinusValue(BlendValue::SourceAlpha))),
                ..Default::default()
            },
            uniforms:vec![UniformDesc::new("Params",UniformType::Float4),UniformDesc::new("Crop",UniformType::Float4),UniformDesc::new("Dim",UniformType::Float1)],
            textures:vec!["BlockNoise1".into(),"PointNoise".into(),"TouchNoise".into(),"Backdrop".into()],
            ..Default::default()
        }).map_err(|e|eprintln!("Noise field material: {e}")).ok();
        if let Some(m)=&material{
            for (key,file) in [("BlockNoise1","BlockNoise1"),("PointNoise","PointNoise"),("TouchNoise","FD_Noise_00000")]{
                let tex=texture(&format!("assets/fx/noise/{file}.png"));
                tex.set_filter(FilterMode::Nearest);
                m.set_texture(key,tex);
            }
        }
        let subtract=load_material(ShaderSource::Glsl{vertex:VERTEX,fragment:MASK},MaterialParams{
            pipeline_params:PipelineParams{
                color_blend:Some(BlendState::new(Equation::Add,BlendFactor::OneMinusValue(BlendValue::DestinationColor),BlendFactor::OneMinusValue(BlendValue::SourceColor))),
                ..Default::default()
            },..Default::default()
        }).map_err(|e|eprintln!("Noise subtraction: {e}")).ok();
        Self{mask,material:if std::env::var("OPPHILON_NOISE_OFF").is_ok(){None}else{material},subtract,snapshot:RefCell::new(None)}
    }

    fn paint(&self,field:&Field,output:&Camera2D){
        set_camera(&Camera2D{render_target:Some(self.mask.clone()),viewport:None,..camera()});
        clear_background(BLACK);
        let mut subtracting=false;
        for b in &field.visible{
            if b.subtract && !subtracting {
                if let Some(mat)=&self.subtract {gl_use_material(mat);}
                subtracting=true;
            }
            let value=b.opacity;
            let color=match b.phase{
                Phase::Active=>Color::new(value,0.,0.,1.),
                Phase::Ready=>Color::new(0.,value,0.,1.),
                Phase::Disabled=>Color::new(0.,0.,value,1.),
            };
            b.paint(color);
        }
        gl_use_default_material();
        set_camera(output);
        if let Some(m)=&self.material{
            // The noise field is the topmost screen-space effect: capture the
            // completed frame (background, lines, notes, effects and HUD) and
            // let the material refract that copy inside the visible zones.
            let (sw,sh)=(screen_width(),screen_height());
            if sw<1.||sh<1.{return;}
            let mut slot=self.snapshot.borrow_mut();
            let recreate=match slot.as_ref(){
                Some(target)=>target.texture.width() as f32!=sw||target.texture.height() as f32!=sh,
                None=>true,
            };
            if recreate{*slot=Some(render_target(sw as u32,sh as u32));}
            let snapshot=slot.as_ref().unwrap();
            // set_camera already flushed the queued scene; flush once more so
            // the copy below also sees any draws queued by the caller.
            unsafe{get_internal_gl().flush();}
            snapshot.texture.grab_screen();
            snapshot.texture.set_filter(FilterMode::Linear);
            // OpenGL snapshots are bottom-up, while the material's topDown()
            // expects a top-down texture. A negative crop height flips the
            // mapping while the crop itself follows the 1600x900 playfield,
            // not the whole (letterboxed) window.
            let canvas=crate::ui::bounds();
            let a=output.world_to_screen(canvas.point());
            let b=output.world_to_screen(vec2(canvas.right(),canvas.bottom()));
            // Do not clamp this rectangle: in tablet layouts part of the
            // 1600x900 playfield can be outside the camera view, and the
            // visible fragments must keep their exact mapping to the screen.
            let left=a.x.min(b.x)/sw;
            let right=a.x.max(b.x)/sw;
            let top=a.y.min(b.y)/sh;
            let bottom=a.y.max(b.y)/sh;
            m.set_uniform("Crop",vec4(left,1.-top,right-left,-(bottom-top)));
            // The scene was already dimmed when it was drawn; do not dim it again.
            m.set_uniform("Dim",1.0_f32);
            m.set_uniform("Params",vec4(field.time,if field.caught.is_empty(){0.}else{1.},1./canvas.w,1./canvas.h));
            m.set_texture("Backdrop",snapshot.texture.clone());
            gl_use_material(m);
            draw_texture_ex(&self.mask.texture,canvas.x,canvas.y,WHITE,DrawTextureParams{dest_size:Some(vec2(canvas.w,canvas.h)),..Default::default()});
            gl_use_default_material();
        }else{
            for b in &field.visible{
                if !b.subtract {b.paint(Color::new(0.8,0.14,0.14,b.opacity*if b.phase==Phase::Active{0.62}else{0.27}));}
            }
        }
    }
}
thread_local! {static RENDERER:Renderer=Renderer::new();}

impl Play{
    pub fn has_noise(&self)->bool{!self.noise.areas.is_empty()||!self.noise.next.is_empty()}
    pub fn noise_contact(&self)->bool{!self.noise.caught.is_empty()}
    pub fn draw_noise(&self,output:&Camera2D){
        if !(self.noise.visible.is_empty()&&self.noise.caught.is_empty()){
            RENDERER.with(|r|r.paint(&self.noise,output));
        }
    }
    pub fn draw_noise_touches(&self){
        for &(id,pos) in &self.noise.caught{
            // Small clusters, locked to the song clock so pausing freezes them.
            let mut seed=(self.noise.time*24.) as u32 ^ (id as u32).wrapping_mul(123457);
            let mut next=||{seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);(seed>>8) as f32/16777216.};
            for _ in 0..102{
                let delta=(vec2(next(),next())-0.5)*vec2(244.,192.);
                let alpha=(1.-delta.length()/125.).clamp(0.,1.)*0.86;
                let p=(pos+delta).floor()/8.;
                let size=8.*(1.+(next()*2.6).floor());
                draw_rectangle(p.x.floor()*8.,p.y.floor()*8.,size,size,Color::new(1.,0.02,0.04,alpha));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::play::Play;
    use crate::ui::{W,H};
    use serde_json::{json,Value};

    fn native(tr:(f32,f32),bl:(f32,f32))->Area{
        Area{
            top_right_percentage:Point{x:tr.0,y:tr.1},
            bottom_left_percentage:Point{x:bl.0,y:bl.1},
            appear_time:0.,enable_time:0.,disable_time:100.,disappear_time:100.,
            is_subtract:false,rotate_events:Vec::new(),move_events:Vec::new(),scale_events:Vec::new(),
        }
    }
    fn close(a:f32,b:f32)->bool{(a-b).abs()<0.05}
    fn canvas()->Rect{Rect{x:0.,y:0.,w:W,h:H}}

    fn rpe_chart(blocks:Option<Value>,options:Option<Value>)->Vec<u8>{
        let mut chart=json!({
            "META":{"RPEVersion":160,"offset":0},
            "BPMList":[{"bpm":120,"startTime":[0,0,1]}],
            "judgeLineList":[{"eventLayers":[{}],"notes":[{"type":1,"startTime":[0,0,1]}]}]
        });
        if let Some(blocks)=blocks{chart["blockAreaList"]=blocks;}
        if let Some(options)=options{chart["noiseAreaOptions"]=options;}
        serde_json::to_vec(&chart).unwrap()
    }

    fn official_block()->Value{
        json!({
            "topRightPercentage":{"x":0.6,"y":0.6},
            "bottomLeftPercentage":{"x":0.4,"y":0.4},
            "appearTime":10.0,"enableTime":11.0,"disappearTime":20.0,
            "isSubtract":true,
            "rotateEvents":[{"anchor":{"x":0.5,"y":0.5},"time":10.5}],
            "moveEvents":[{"endPosition":{"x":0.5,"y":0.5},"time":10.0}],
            "scaleEvents":[{"anchor":{"x":0.5,"y":0.5},"time":10.0,"scale":{"x":2.0,"y":2.0}}]
        })
    }

    #[test]
    fn official_blocks_accept_optional_fields_and_expose_visible_geometry(){
        let bytes=rpe_chart(Some(json!([official_block()])),None);
        let mut play=Play::new(&bytes).unwrap();
        play.noise.update(12.,false,&mut Vec::new(),play.chart_viewport());
        let blocks=&play.noise.visible;
        assert_eq!(blocks.len(),1);
        let b=blocks[0];
        assert!(matches!(b.phase,Phase::Disabled));
        assert!(b.subtract&&!b.next);
        // Missing disableTime defaults to 0, so this area is never active.
        assert!((b.center-vec2(800.,450.)).length()<0.05);
        // Missing rotation defaults to 0; scale defaults to the single key's value.
        assert!((b.half-vec2(320.,180.)).length()<0.05);
        assert!(b.angle.abs()<1e-5);
        assert!((b.opacity-1.).abs()<1e-5);
    }

    #[test]
    fn official_blocks_are_parsed_from_pec_with_case_alias(){
        let chart=json!({
            "formatVersion":3,"offset":0,
            "judgeLineList":[{"bpm":120,"notesAbove":[{"type":1,"time":0,"positionX":0,"speed":1}]}],
            "BlockAreaList":[official_block()]
        });
        let bytes=serde_json::to_vec(&chart).unwrap();
        let mut play=Play::new(&bytes).unwrap();
        play.noise.update(12.,false,&mut Vec::new(),play.chart_viewport());
        assert_eq!(play.noise.visible.len(),1);
    }

    #[test]
    fn malformed_and_unknown_rpe_blocks_report_the_entry_index(){
        let bytes=rpe_chart(Some(json!([{"Name":"unknown"}])),None);
        let err=Play::new(&bytes).err().unwrap();
        assert!(err.contains("blockAreaList[0]"),"{err}");
        let bytes=rpe_chart(Some(json!([{
            "bottomLeft":{"x":0.,"y":0.},
            "bottomLeftPercentage":{"x":0.,"y":0.}
        }])),None);
        let err=Play::new(&bytes).err().unwrap();
        assert!(err.contains("blockAreaList[0]"),"{err}");
    }

    #[test]
    fn official_transform_replays_anchor_chains_and_move_delta(){
        let mut area=native((0.6,0.7),(0.4,0.3));
        area.appear_time=0.;area.enable_time=1.;area.disable_time=3.;area.disappear_time=4.;
        area.rotate_events=vec![
            NativeRotate{anchor:Point{x:0.6,y:0.4},time:0.,ease_type:0,rotation:0.},
            NativeRotate{anchor:Point{x:0.6,y:0.4},time:3.,ease_type:0,rotation:90.},
        ];
        area.move_events=vec![
            NativeMove{end_position:Point{x:0.5,y:0.5},time:0.,ease_type_x:1,ease_type_y:2},
            NativeMove{end_position:Point{x:0.75,y:0.6},time:4.,ease_type_x:0,ease_type_y:0},
        ];
        area.scale_events=vec![
            NativeScale{anchor:Point{x:0.25,y:0.75},time:0.,ease_type_x:4,ease_type_y:5,scale:Point{x:1.,y:1.}},
            NativeScale{anchor:Point{x:0.25,y:0.75},time:2.,ease_type_x:0,ease_type_y:0,scale:Point{x:2.,y:0.5}},
        ];
        for &t in &[0.0f32,0.3,1.5,2.0,2.75,3.0,3.99]{
            let (center,half,rotation)=area.transform(t,canvas());
            let u=(t/4.) as f32;
            let v=((t/2.) as f32).min(1.);
            let sx=1.+ease(4,v);
            let sy=1.-0.5*ease(5,v);
            let ang=((t/3.) as f32).min(1.)*std::f32::consts::FRAC_PI_2;
            let scaled=vec2(800.+400.*(sx-1.),450.+225.*(1.-sy));
            let anchor=vec2(0.6*W,0.4*H);
            let rotated=anchor+Vec2::from_angle(ang).rotate(scaled-anchor);
            let expected=rotated+vec2(400.*ease(1,u),90.*ease(2,u));
            assert!((center-expected).length()<0.05,"t={t} got {center:?} want {expected:?}");
            let base=vec2(0.2*W,0.4*H);
            let expected_half=vec2((base.x*sx).abs(),(base.y*sy).abs())*0.5;
            assert!((half-expected_half).length()<0.05,"t={t} got {half:?} want {expected_half:?}");
            assert!((rotation-((t/3.).min(1.)*90.)).abs()<1e-4,"t={t} rotation {rotation}");
        }
    }

    #[test]
    fn official_first_key_sets_shape_without_moving_the_center(){
        let mut area=native((0.6,0.6),(0.4,0.4));
        area.scale_events=vec![NativeScale{anchor:Point{x:0.,y:0.},time:10.,ease_type_x:0,ease_type_y:0,scale:Point{x:2.,y:3.}}];
        area.rotate_events=vec![NativeRotate{anchor:Point{x:1.,y:1.},time:10.,ease_type:0,rotation:45.}];
        let (center,half,rotation)=area.transform(9.,canvas());
        assert!((center-vec2(800.,450.)).length()<1e-4);
        assert!((half-vec2(160.,90.)).length()<1e-4);
        assert_eq!(rotation,0.);
        let (center,half,rotation)=area.transform(10.,canvas());
        assert!((center-vec2(800.,450.)).length()<1e-4,"first key orbited the centre: {center:?}");
        assert!((half-vec2(320.,270.)).length()<0.05,"{half:?}");
        assert!((rotation-45.).abs()<1e-5);
    }

    #[test]
    fn official_completed_scale_anchor_deltas_survive_move_and_zero_scale(){
        let mut area=native((0.52,0.52),(0.48,0.48));
        area.move_events=vec![NativeMove{end_position:Point{x:0.5,y:0.5},time:0.,ease_type_x:0,ease_type_y:0}];
        area.scale_events=vec![
            NativeScale{anchor:Point{x:1.,y:0.5},time:0.,ease_type_x:0,ease_type_y:0,scale:Point{x:1.,y:1.}},
            NativeScale{anchor:Point{x:0.,y:0.5},time:1.,ease_type_x:0,ease_type_y:0,scale:Point{x:2.,y:1.}},
            NativeScale{anchor:Point{x:0.5,y:0.5},time:2.,ease_type_x:0,ease_type_y:0,scale:Point{x:4.,y:1.}},
        ];
        assert!(close(area.transform(1.,canvas()).0.x,0.));
        assert!(close(area.transform(2.,canvas()).0.x,0.));
        assert_eq!(scale_center(vec2(0.2,0.3),vec2(0.,0.),vec2(2.,2.),vec2(0.,0.)),vec2(0.2,0.3));
    }

    #[test]
    fn official_rotation_orbits_its_anchor_and_uses_the_current_key_easing(){
        let mut area=native((0.52,0.52),(0.48,0.48));
        area.rotate_events=vec![
            NativeRotate{anchor:Point{x:1.,y:0.5},time:0.,ease_type:0,rotation:0.},
            NativeRotate{anchor:Point{x:1.,y:0.5},time:10.,ease_type:0,rotation:90.},
        ];
        let (center,_,rotation)=area.transform(10.,canvas());
        assert!((center-vec2(1600.,-350.)).length()<0.05,"{center:?}");
        assert!((rotation-90.).abs()<1e-5);

        // HoldStart holds the outgoing value; JumpToEnd jumps to the next one.
        let mut area=native((0.52,0.52),(0.48,0.48));
        area.scale_events=vec![
            NativeScale{anchor:Point{x:0.5,y:0.5},time:0.,ease_type_x:13,ease_type_y:13,scale:Point{x:1.,y:1.}},
            NativeScale{anchor:Point{x:0.5,y:0.5},time:1.,ease_type_x:0,ease_type_y:0,scale:Point{x:2.,y:2.}},
        ];
        assert!((area.transform(0.5,canvas()).1.x-32.).abs()<0.05);
        area.scale_events[0].ease_type_x=14;area.scale_events[0].ease_type_y=14;
        assert!((area.transform(0.5,canvas()).1.x-64.).abs()<0.05);

        let mut area=native((0.52,0.52),(0.48,0.48));
        area.move_events=vec![
            NativeMove{end_position:Point{x:0.75,y:0.5},time:0.,ease_type_x:14,ease_type_y:14},
            NativeMove{end_position:Point{x:0.75,y:0.5},time:1.,ease_type_x:0,ease_type_y:0},
        ];
        assert!((area.transform(0.5,canvas()).0.x-1200.).abs()<0.05);
    }

    fn next_blocks()->Value{
        json!([{
            "bottomLeft":{"x":300.,"y":100.},
            "topRight":{"x":600.,"y":400.},
            "appearTime":[0,0,1],"disappearTime":[8,0,1],
            "activeIntervals":[{"startTime":[2,0,1],"endTime":[4,0,1]}],
            "rotateEvents":[{"startTime":[0,0,1],"endTime":[2,0,1],"start":0.,"end":90.,"easingType":1,"anchor":{"x":450.,"y":250.}}],
            "moveXEvents":[{"startTime":[0,0,1],"endTime":[2,0,1],"start":450.,"end":550.,"easingType":1}]
        }])
    }

    #[test]
    fn rpe_next_blocks_use_canvas_geometry_global_beats_and_ready_flash(){
        let bytes=rpe_chart(Some(next_blocks()),None);
        let mut play=Play::new(&bytes).unwrap();
        assert!(play.has_noise());
        let sample=|play:&mut Play,time:f32|{
            play.noise.update(time,false,&mut Vec::new(),play.chart_viewport());
            play.noise.visible.first().copied()
        };
        let disabled=sample(&mut play,0.25).unwrap();
        assert!(matches!(disabled.phase,Phase::Disabled));
        // 120 BPM: the 0..2 beat move spans 0..1 s and reaches 475 at 0.25 s.
        let px=|canvas:f32|(canvas*NEXT_UNIT as f32*800.+800.,450.-250.);
        assert!((disabled.center.x-px(475.).0).abs()<0.01,"{:?}",disabled.center);
        assert!((disabled.center.y-200.).abs()<0.01);
        assert!((disabled.half.x-(150.*1600./1350.)).abs()<0.01);
        assert!((disabled.half.y-150.).abs()<0.01);
        assert!((disabled.angle-22.5_f32.to_radians()).abs()<1e-4,"{}",disabled.angle);
        let ready=sample(&mut play,0.7).unwrap();
        assert!(matches!(ready.phase,Phase::Ready));
        let active=sample(&mut play,1.5).unwrap();
        assert!(matches!(active.phase,Phase::Active));
        assert!((active.center.x-px(550.).0).abs()<0.01);
        assert!(matches!(sample(&mut play,2.5).unwrap().phase,Phase::Disabled));
        assert!(sample(&mut play,4.).is_none());
    }

    #[test]
    fn rpe_next_invalid_events_and_beats_are_reported(){
        for (field,value) in [
            ("appearTime",json!([0,0,0])),
            ("disappearTime",json!([-1,0,1])),
            ("rotateEvents",json!([{"startTime":[0,0,1],"endTime":[1,0,1],"start":0,"end":90}])),
            ("moveXEvents",json!([{"startTime":[0,0,1],"endTime":[1,0,1],"start":0,"end":10,"easingType":0}])),
        ]{
            let mut block=next_blocks()[0].clone();
            block[field]=value;
            let bytes=rpe_chart(Some(json!([block])),None);
            assert!(Play::new(&bytes).is_err(),"{field}");
        }
    }

    #[test]
    fn rpe_next_ignore_triple_inversion_changes_blocking(){
        let block=|invert:bool|{
            let mut b=next_blocks()[0].clone();
            b.as_object_mut().unwrap().remove("rotateEvents");
            b.as_object_mut().unwrap().remove("moveXEvents");
            b["isInvert"]=json!(invert);
            b
        };
        let blocks=json!([block(true),block(true),block(true)]);
        let bytes=rpe_chart(Some(blocks.clone()),None);
        let mut play=Play::new(&bytes).unwrap();
        play.noise.update(1.5,false,&mut Vec::new(),play.chart_viewport());
        let point=vec2(450.*1600./1350.+800.,450.-250.);
        assert!(play.noise.blocked(point));
        let bytes=rpe_chart(Some(blocks),Some(json!({"ignoreTripleInversion":true})));
        let mut play=Play::new(&bytes).unwrap();
        play.noise.update(1.5,false,&mut Vec::new(),play.chart_viewport());
        assert!(!play.noise.blocked(point));
    }

    #[test]
    fn explicit_embedded_lists_take_precedence_over_external_blocks(){
        let sidecar=serde_json::to_vec(&json!({"blockAreaList":[official_block()]})).unwrap();
        let empty=rpe_chart(Some(json!([])),None);
        let play=Play::with_blocks(&empty,Some((b"not JSON","chart.blockAreaList.json")),0.,false).unwrap();
        assert!(!play.has_noise());
        let embedded=rpe_chart(Some(json!([official_block()])),None);
        let play=Play::with_blocks(&embedded,Some((&sidecar,"chart.blockAreaList.json")),0.,false).unwrap();
        assert!(play.has_noise());
    }

    #[test]
    fn rpe_sidecar_lists_load_when_no_embedded_list_exists(){
        let sidecar=serde_json::to_vec(&json!({"BlockAreaList":[official_block()]})).unwrap();
        let bytes=serde_json::to_vec(&json!({
            "META":{"offset":0},"BPMList":[{"bpm":120,"startTime":[0,0,1]}],
            "judgeLineList":[{"eventLayers":[{}],"notes":[{"type":1,"startTime":[0,0,1]}]}]
        })).unwrap();
        let play=Play::with_blocks(&bytes,Some((&sidecar,"chart.blockAreaList.json")),0.,false).unwrap();
        assert!(play.has_noise());
        let err=Play::with_blocks(&bytes,Some((b"{}","chart.blockAreaList.json")),0.,false).err().unwrap();
        assert!(err.contains("chart.blockAreaList.json"),"{err}");
    }

    #[test]
    fn rpe_sidecar_files_are_discovered_beside_the_chart(){
        let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir=std::env::temp_dir().join(format!("opphilon-noise-{}-{stamp}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bytes=serde_json::to_vec(&json!({
            "META":{"offset":0},"BPMList":[{"bpm":120,"startTime":[0,0,1]}],
            "judgeLineList":[{"eventLayers":[{}],"notes":[{"type":1,"startTime":[0,0,1]}]}]
        })).unwrap();
        std::fs::write(dir.join("chart.json"),bytes).unwrap();
        std::fs::write(dir.join("chart.blockAreaList.json"),serde_json::to_vec(&json!({"blockAreaList":[official_block()]})).unwrap()).unwrap();
        let path=dir.join("chart.json").to_string_lossy().into_owned();
        let play=Play::load_file(&path,0.,false).unwrap();
        assert!(play.has_noise());
        let _=std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn embedded_lists_ignore_stale_ambiguous_sidecars(){
        let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir=std::env::temp_dir().join(format!("opphilon-noise-precedence-{}-{stamp}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("stale.blockAreaList.json"),b"not JSON").unwrap();
        std::fs::write(dir.join("other.blockAreaList.json"),b"not JSON").unwrap();
        let embedded=rpe_chart(Some(json!([official_block()])),None);
        std::fs::write(dir.join("chart.json"),&embedded).unwrap();
        let path=dir.join("chart.json").to_string_lossy().into_owned();
        let play=Play::load_file(&path,0.,false).unwrap();
        assert!(play.has_noise());
        // Without an embedded list the same ambiguous directory is reported.
        let bare=serde_json::to_vec(&json!({
            "META":{"offset":0},"BPMList":[{"bpm":120,"startTime":[0,0,1]}],
            "judgeLineList":[{"eventLayers":[{}],"notes":[{"type":1,"startTime":[0,0,1]}]}]
        })).unwrap();
        std::fs::write(dir.join("bare.json"),bare).unwrap();
        let path=dir.join("bare.json").to_string_lossy().into_owned();
        let err=Play::load_file(&path,0.,false).err().unwrap();
        assert!(err.contains("Multiple blockAreaList"),"{err}");
        let _=std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wide_safe_area_aligns_native_lines_notes_and_noise(){
        let frame=crate::ui::play_area::Frame::new(
            vec2(1920.,884.),Default::default(),[98./1920.,52./884.,0.,69./884.]);
        crate::ui::set_test_canvas(Some(frame.canvas));
        let chart=json!({
            "formatVersion":3,"offset":0,
            "judgeLineList":[{"bpm":120,
                "judgeLineMoveEvents":[{"startTime":0,"endTime":32,"start":0.185,"end":0.185,"start2":0.5,"end2":0.5}],
                "judgeLineRotateEvents":[{"startTime":0,"endTime":32,"start":90,"end":90}],
                "notesAbove":[{"type":1,"time":32,"positionX":1,"speed":1}]}],
            "blockAreaList":[{"topRightPercentage":{"x":0.815,"y":0.815},"bottomLeftPercentage":{"x":0.185,"y":0.185},
                "appearTime":0.0,"enableTime":0.0,"disableTime":1.0,"disappearTime":1.0}]
        });
        let mut play=Play::new(&serde_json::to_vec(&chart).unwrap()).unwrap();
        play.update(0.,true);
        let pose=play.poses(0.)[0];
        let block=play.noise.visible[0];
        assert!(close(pose.origin.x,block.center.x-block.half.x));
        assert!(close(frame.viewport.x+(pose.origin.x-frame.canvas.x)*frame.viewport.w/frame.canvas.w,98.+0.185*1822.));
        assert!(close(pose.target(play.notes[0].x).x,pose.origin.x));
        assert!(close(pose.normal.length(),1.));
        assert!(close(play.chart_viewport().w,frame.canvas.w));
        play.set_community(true);
        play.update(0.,true);
        assert!(close(play.chart_viewport().w,1600.));
        let block=play.noise.visible[0];
        assert!(close(play.poses(0.)[0].origin.x,block.center.x-block.half.x));
    }

    #[test]
    fn noise_coordinates_follow_a_non_16_9_canvas(){
        let design=Rect{x:0.,y:0.,w:W,h:H};
        let canvas=Rect{x:-260.,y:0.,w:2120.,h:900.};
        let full=json!([{
            "topRightPercentage":{"x":1.0,"y":1.0},
            "bottomLeftPercentage":{"x":0.0,"y":0.0},
            "appearTime":0.0,"enableTime":0.0,"disableTime":100.0,"disappearTime":100.0
        }]);
        let mut play=Play::new(&rpe_chart(Some(full),None)).unwrap();
        crate::ui::set_test_canvas(Some(canvas));
        play.noise.update(1.,false,&mut Vec::new(),play.chart_viewport());
        let block=play.noise.visible[0];
        assert!((block.center-vec2(canvas.center().x,canvas.y+canvas.h*0.5)).length()<0.01,"{:?}",block.center);
        assert!((block.half-vec2(canvas.w*0.5,canvas.h*0.5)).length()<0.01,"{:?}",block.half);

        let mut play=Play::new(&rpe_chart(Some(next_blocks()),None)).unwrap();
        play.noise.update(0.25,false,&mut Vec::new(),play.chart_viewport());
        let block=play.noise.visible[0];
        assert!((block.center.x-(canvas.x+(475./1350.+0.5)*canvas.w)).abs()<0.01,"{:?}",block.center);
        assert!((block.center.y-(canvas.y+(0.5-250./900.)*canvas.h)).abs()<0.01,"{:?}",block.center);
        assert!((block.half.x-150./1350.*canvas.w).abs()<0.01,"{:?}",block.half);
        assert!((block.half.y-150./900.*canvas.h).abs()<0.01,"{:?}",block.half);
        crate::ui::set_test_canvas(Some(design));
    }

    #[test]
    fn reference_next_export_samples_match_all_areas() {
        let chart:Value=serde_json::from_str(include_str!("../../tests/fixtures/rpe-next/chart.json")).unwrap();
        let bpms:Vec<(f64,f64)>=chart["BPMList"].as_array().unwrap().iter().map(|b|{
            let st=b["startTime"].as_array().unwrap();
            (st[0].as_f64().unwrap()+st[1].as_f64().unwrap()/st[2].as_f64().unwrap(),b["bpm"].as_f64().unwrap())
        }).collect();
        let parsed=parse_embedded(chart["blockAreaList"].as_array().unwrap().clone(),&bpms).unwrap();
        assert_eq!(parsed.next.len(),61);
        let samples:Value=serde_json::from_str(include_str!("../../tests/fixtures/rpe-next/samples.json")).unwrap();
        let unit_x=NEXT_UNIT as f32*800.;
        for sample in samples["samples"].as_array().unwrap(){
            let id=sample["id"].as_u64().unwrap() as usize;
            let time=sample["time"].as_f64().unwrap();
            let state=sample["state"].as_str().unwrap();
            let actual=parsed.next[id].sample(time,false,canvas());
            if state.starts_with("hidden"){assert!(actual.is_none(),"id={id} time={time}");continue;}
            let expected:Vec<Vec2>=sample["points"].as_array().unwrap().iter().map(|p|{
                vec2(p["x"].as_f64().unwrap() as f32,p["y"].as_f64().unwrap() as f32)
            }).collect();
            let Some((block,mix))=actual else{
                assert!((expected[0]-expected[1]).length()<1e-3||(expected[1]-expected[2]).length()<1e-3,"id={id} time={time}");
                continue;
            };
            let got_state=match block.phase{Phase::Disabled=>"disabled",Phase::Ready=>"ready",Phase::Active=>"active"};
            assert_eq!(got_state,state,"id={id} time={time}");
            assert!((mix as f64-sample["mix"].as_f64().unwrap()).abs()<1e-6,"id={id} time={time}");
            let center=vec2((block.center.x-800.)/unit_x,450.-block.center.y);
            let target=vec2(sample["center"]["x"].as_f64().unwrap() as f32,sample["center"]["y"].as_f64().unwrap() as f32);
            assert!((center-target).length()<0.01,"id={id} time={time} center {center:?} != {target:?}");
            let half=vec2(block.half.x/unit_x,block.half.y);
            let rotation=Vec2::from_angle(-block.angle);
            let corners:Vec<Vec2>=[(-1.,-1.),(1.,-1.),(1.,1.),(-1.,1.)].iter().map(|&(x,y)|{
                center+rotation.rotate(vec2(x*half.x,y*half.y))
            }).collect();
            for expected in expected{
                let error=corners.iter().map(|q|(*q-expected).length()).fold(f32::INFINITY,f32::min);
                assert!(error<0.01,"id={id} time={time} expected {expected:?} corners {corners:?}");
            }
        }
    }
}
