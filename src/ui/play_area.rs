//! Map the device's drawable surface to one playable viewport. All insets
//! use top-left coordinates; only the final GPU viewport has a bottom origin.
use super::*;
use serde::{Deserialize,Serialize};
use std::{cell::Cell,time::{Duration,Instant}};

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
pub enum Aspect{
    #[default] Auto,
    #[serde(rename="16:9")] Wide,
    #[serde(rename="16:10")] Laptop,
    #[serde(rename="4:3")] Tablet,
}
impl Aspect{
    pub const ALL:[Self;4]=[Self::Auto,Self::Wide,Self::Laptop,Self::Tablet];
    pub fn label(self)->&'static str{
        match self{Self::Auto=>"自适应",Self::Wide=>"16:9",Self::Laptop=>"16:10",Self::Tablet=>"4:3"}
    }
    fn ratio(self)->Option<f32>{
        match self{Self::Auto=>None,Self::Wide=>Some(16./9.),Self::Laptop=>Some(1.6),Self::Tablet=>Some(4./3.)}
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
#[serde(default)]
pub struct PlayArea{
    pub system:bool,
    pub aspect:Aspect,
    /// Percentage of the fitted playfield. Note-size calibration is separate.
    pub scale:f32,
    /// Extra left, top, right, bottom padding in percent of the safe surface.
    pub margins:[f32;4],
}
impl Default for PlayArea{
    fn default()->Self{Self{system:true,aspect:Aspect::Auto,scale:100.,margins:[0.;4]}}
}
pub const MIN_SCALE:f32=65.;
pub const MAX_MARGIN:f32=20.;

fn finite(value:f32,default:f32)->f32{if value.is_finite(){value}else{default}}

impl PlayArea{
    pub fn normalized(mut self)->Self{
        self.scale=finite(self.scale,100.).clamp(MIN_SCALE,100.);
        self.margins=self.margins.map(|x|finite(x,0.).clamp(0.,MAX_MARGIN));
        self
    }
    pub fn device_rect(self,size:Vec2,system:[f32;4])->Rect{
        let [l,t,r,b]=if self.system{system.map(|x|finite(x,0.).clamp(0.,0.25))}else{[0.;4]};
        Rect::new(size.x*l,size.y*t,size.x*(1.-l-r),size.y*(1.-t-b))
    }
    pub fn padded_rect(self,size:Vec2,system:[f32;4])->Rect{
        let cfg=self.normalized();
        let device=cfg.device_rect(size,system);
        let [l,t,r,b]=cfg.margins.map(|p|p/100.);
        Rect::new(device.x+l*device.w,device.y+t*device.h,
            device.w*(1.-l-r),device.h*(1.-t-b))
    }
    /// A fixed aspect is fitted inside the remaining area. Margins never
    /// stretch a 16:9 chart to a different ratio when that preset is active.
    pub fn resolve(self,size:Vec2,system:[f32;4])->Rect{
        let size=size.round().max(Vec2::ONE);
        let cfg=self.normalized();
        let available=cfg.padded_rect(size,system);
        let mut fit=vec2(available.w,available.h);
        if let Some(aspect)=cfg.aspect.ratio(){
            fit.x=fit.x.min(fit.y*aspect);
            fit.y=fit.y.min(fit.x/aspect);
        }
        let extent=(fit*(cfg.scale/100.)).round().max(Vec2::ONE).min(size);
        let origin=(available.center()-extent*0.5).round().clamp(Vec2::ZERO,size-extent);
        Rect::new(origin.x,origin.y,extent.x,extent.y)
    }
}

#[derive(Clone,Copy,Debug)]
pub struct Frame{
    pub screen:Vec2,
    pub viewport:Rect,
    pub canvas:Rect,
}
impl Frame{
    pub fn new(size:Vec2,cfg:PlayArea,system:[f32;4])->Self{
        let screen=size.round().max(Vec2::ONE);
        let viewport=cfg.resolve(screen,system);
        let canvas=super::fill_bounds_for(viewport.w,viewport.h);
        Self{screen,viewport,canvas}
    }
    pub fn gpu_viewport(self)->(i32,i32,i32,i32){
        let v=self.viewport;
        (v.x as i32,(self.screen.y-v.bottom()) as i32,v.w as i32,v.h as i32)
    }
    pub fn point(self,p:Vec2)->Vec2{
        let v=self.viewport;
        self.canvas.point()+(p-v.point())*vec2(self.canvas.w/v.w,self.canvas.h/v.h)
    }
    pub fn window_canvas(self)->Rect{
        let p=self.point(Vec2::ZERO);
        let size=self.point(self.screen)-p;
        Rect::new(p.x,p.y,size.x,size.y)
    }
    pub fn inset(self)->bool{self.viewport.w!=self.screen.x||self.viewport.h!=self.screen.y}
}

thread_local!{
    static ACTIVE:Cell<PlayArea>=Cell::new(PlayArea::default());
    static FRAME:Cell<Option<Frame>>=const{Cell::new(None)};
    static NATIVE:Cell<Option<(Instant,Vec2,[f32;4])>>=const{Cell::new(None)};
}

pub fn size()->Vec2{vec2(screen_width(),screen_height()).round().max(Vec2::ONE)}
pub fn system()->[f32;4]{
    if !crate::mobile::available(){return [0.;4];}
    let size=size();
    if let Some((last,previous,insets))=NATIVE.get()
        && previous==size && last.elapsed()<Duration::from_millis(250){return insets;}
    let value=crate::mobile::safe_insets();
    NATIVE.set(Some((Instant::now(),size,value)));
    value
}

pub fn activate(cfg:PlayArea){
    ACTIVE.set(cfg.normalized());
    refresh();
}
pub(super) fn refresh(){
    if layout()!=Layout::Play{return;}
    let cfg=ACTIVE.get();
    let insets=if cfg.system{system()}else{[0.;4]};
    FRAME.set(Some(Frame::new(size(),cfg,insets)));
}
pub fn current()->Option<Frame>{
    if layout()==Layout::Play{FRAME.get()}else{None}
}

/// Paint a heavily blurred cover illustration behind the viewport. The
/// scissored game camera subsequently draws only inside the safe frame.
pub fn draw_margins(image_name:&str,brightness:f32)->Rect{
    let Some(frame)=current().filter(|f|f.inset())else{return bounds();};
    let full=frame.window_canvas();
    let mut camera_out=camera();
    camera_out.viewport=Some((0,0,frame.screen.x as i32,frame.screen.y as i32));
    camera_out.target=full.center();
    camera_out.zoom=vec2(2./full.w,2./full.h);
    set_camera(&camera_out);
    let k=brightness*0.85;
    // `~` asks the UI texture cache for its reduced-resolution, wide-blur
    // variant; this is the same heavy blur used by menu backgrounds.
    image(&format!("~{image_name}"),full.x,full.y,full.w,full.h,Color::new(k,k,k,1.));
    set_camera(&camera());
    full
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn fullscreen_keeps_the_existing_tablet_and_ultrawide_mapping(){
        for (w,h) in [(1600.,900.),(1280.,960.),(2340.,1080.),(1111.,783.)]{
            let f=Frame::new(vec2(w,h),PlayArea::default(),[0.;4]);
            assert_eq!(f.viewport,Rect::new(0.,0.,w,h));
            assert_eq!(f.canvas,super::super::fill_bounds_for(w,h));
            assert_eq!(f.gpu_viewport(),(0,0,w as i32,h as i32));
            assert!(!f.inset());
        }
    }
    #[test]
    fn asymmetric_cutout_and_extra_padding_round_trip(){
        let cfg=PlayArea{scale:90.,margins:[4.,1.,0.,3.],aspect:Aspect::Wide,..Default::default()};
        let f=Frame::new(vec2(2420.,1080.),cfg,[0.05,0.,0.,0.03]);
        let v=f.viewport;
        assert!(v.x>121. && v.bottom()<1048. && v.center().x>1210.);
        assert!((v.w/v.h-16./9.).abs()<0.002);
        assert_eq!(f.gpu_viewport().1,1080-v.bottom() as i32);
        assert!(f.point(v.center()).distance(vec2(800.,450.))<0.001);
        assert!(f.point(v.point()).distance(f.canvas.point())<0.001);
        assert!(f.point(vec2(v.right(),v.bottom())).distance(vec2(f.canvas.right(),f.canvas.bottom()))<0.001);
        assert!(!f.canvas.contains(f.point(vec2(v.x-2.,v.center().y))));
        assert!(f.window_canvas().center().distance(f.point(f.screen*0.5))<0.002);
    }
    #[test]
    fn aspect_fit_and_invalid_profile_values_are_bounded(){
        for dims in [vec2(1.,1.),vec2(1280.,960.),vec2(2400.,1080.),vec2(900.,1600.)]{
            for ratio in Aspect::ALL{
                let cfg=PlayArea{system:false,aspect:ratio,margins:[-1.,f32::NAN,24.,4.],scale:0.};
                let v=cfg.resolve(dims,[0.11;4]);
                assert!(v.x>=0. && v.y>=0. && v.w>=1. && v.h>=1. && v.right()<=dims.x && v.bottom()<=dims.y);
                assert_eq!(v,cfg.resolve(dims,[0.;4]));
                if dims.x>1. && let Some(r)=ratio.ratio(){assert!((v.w/v.h-r).abs()<0.005);}
            }
        }
    }
}
