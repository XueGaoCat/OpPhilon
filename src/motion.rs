//! Scroll positions are measured in virtual pixels. While tracking, movement
//! follows the finger 1:1. Release speed, not the number of frames, sets travel.
use macroquad::prelude::{Vec2,vec2};

#[derive(Default,Clone,Debug)]
pub(crate) struct Scroll {
    pub pos:f32,
    destination:f32,
    velocity:f32,
    decay:f32,
    wait:f32,
    /// Keep the plain exponential rate instead of the scroll snap boost.
    soft:bool,
    pub tracking:bool,
    moved:bool,
}
impl Scroll {
    pub fn at(pos:f32)->Self{Self{pos,destination:pos,..Default::default()}}
    pub fn teleport(&mut self,pos:f32){*self=Self::at(pos);}
    pub fn target(&self)->f32{self.destination}
    /// Move the reference point while preserving any drag or inertial motion.
    pub fn shift(&mut self,amount:f32){self.pos+=amount;self.destination+=amount;}
    pub fn moving(&self)->bool{self.tracking||(self.pos-self.destination).abs()>0.004}
    pub fn to(&mut self,target:f32){
        self.tracking=false; self.velocity=0.; self.destination=target;
        self.decay=15.; self.wait=0.; self.soft=false;
    }
    /// Hold for `wait` seconds, then approach the target exponentially.
    /// The real settings strip ticks after a short delay with a time
    /// constant near 0.1 s, much softer than the scroll flings.
    pub fn to_after(&mut self,target:f32,wait:f32,decay:f32){
        self.tracking=false; self.velocity=0.; self.destination=target;
        self.decay=decay; self.wait=wait.max(0.); self.soft=true;
    }
    pub fn start(&mut self){
        self.teleport(self.pos);
        self.tracking=true;
    }
    pub fn drag(&mut self,delta:f32,dt:f32,limit:f32){
        if !self.tracking{return;}
        let dt=dt.clamp(0.001,0.08);
        let raw=self.pos+delta;
        let edge=raw.clamp(0.,limit);
        self.pos=if raw!=edge {
            let overshoot=if self.pos<0.||self.pos>limit{self.pos-self.pos.clamp(0.,limit)}else{0.};
            edge+(overshoot+(raw-edge-overshoot)*0.31).clamp(-82.,82.)
        }else{raw};
        let instantaneous=(delta/dt).clamp(-6800.,6800.);
        let amount=if !self.moved && delta!=0.{1.}else{1.-(-dt*20.).exp()};
        self.velocity+=(instantaneous-self.velocity)*amount;
        self.moved|=delta!=0.;
    }
    pub fn release(&mut self,limit:f32,coast:f32,snap:f32){
        if !self.tracking{return;}
        let speed=if self.velocity.abs()>70. {self.velocity}else{0.};
        let wanted=self.pos+speed*coast;
        let target=if snap>0. {(wanted/snap).round()*snap}else{wanted};
        self.to(target.clamp(0.,limit));
        let dx=self.destination-self.pos;
        if dx.abs()>12. && speed*dx>0. {
            self.decay=(speed/dx).clamp(2.2,15.);
        }
    }
    pub fn tick(&mut self,dt:f32){
        if self.tracking {return;}
        if self.wait>0.{
            let used=dt.min(self.wait);
            self.wait-=used;
            if used<dt {self.tick(dt-used);}
            return;
        }
        let remain=self.destination-self.pos;
        if remain.abs()<0.004 {self.pos=self.destination;return;}
        let k=if self.soft{self.decay}else{self.decay.max(if remain.abs()<34. {14.}else if remain.abs()<122. {6.5}else{0.})};
        self.pos+=remain*(1.-(-dt.clamp(0.,0.1)*k).exp());
    }
}

#[derive(Debug,Clone,Copy,PartialEq)]
pub enum Axis { List, Cover }
impl Axis {
    pub fn from_point(p:Vec2)->Option<Self>{
        use crate::ui::{Plate,W,top,bottom};
        if p.x<0.||p.x>=W||p.y<top()||p.y>=bottom(){return None;}
        if Plate::top(815.,183.,698.,429.).contains(p){Some(Self::Cover)}
        else if p.y>top()+105. && p.x<815.-(p.y-183.)*crate::ui::LEAN {Some(Self::List)}
        else{None}
    }
    pub fn scale(self)->f32{if self==Self::Cover{LIST_STEP/COVER_HEIGHT}else{1.}}
}
pub const LIST_STEP:f32=100./1.2;
pub const COVER_HEIGHT:f32=514.48/1.2;

pub const DECK_LEFT:f32=232.5;
pub const NARROW:f32=175.5;
pub const EXPANDED:f32=725.5;
pub const GAP:f32=70.;
pub const PITCH:f32=NARROW+GAP;
pub const CARD_HEIGHT:f32=800./1.2;
pub const CARD_TOP:f32=140./1.2;

#[derive(Debug,Default)]
pub struct Deck {
    /// This scroll is independent of the expanded item.
    pub offset:Scroll,
    widths:Vec<f32>,
    focus:usize,
}
impl Deck{
    fn extent(total:usize)->f32{(2.*DECK_LEFT+PITCH*total.saturating_sub(1) as f32+EXPANDED-crate::ui::slant(CARD_HEIGHT)-crate::ui::W).max(0.)}
    pub fn limit(&self)->f32{Self::extent(self.widths.len())}
    pub fn reset(&mut self,id:usize,total:usize){
        self.widths=vec![NARROW;total];self.widths[id]=EXPANDED;
        self.focus=id;
        self.offset.teleport((id.saturating_sub(1) as f32*PITCH).min(self.limit()));
    }
    pub fn open(&mut self,id:usize,keyboard:bool){
        self.focus=id;
        let left=DECK_LEFT+id as f32*PITCH;
        let lower_edge=left-crate::ui::slant(CARD_HEIGHT);
        let right=left+EXPANDED;
        let old=self.offset.pos;
        // Tapping a card does not centre the entire row. Keep the area under
        // the finger, only pan if the Play control would be off screen.
        let target=if keyboard {left+EXPANDED*0.5-crate::ui::slant(CARD_HEIGHT*0.5)-800.}
            else if right-old>crate::ui::W+108. {right-crate::ui::W-18.}
            else if lower_edge-old<0. {lower_edge-54.}else{old};
        self.offset.to(target.clamp(0.,self.limit()));
    }
    pub fn tick(&mut self,id:usize,total:usize,dt:f32){
        if self.widths.len()!=total||self.focus!=id {self.reset(id,total);}
        let amount=1.-(-dt.min(0.1)*13.5).exp();
        for (i,w) in self.widths.iter_mut().enumerate(){
            let target=if i==id{EXPANDED}else{NARROW};
            *w+=(target-*w)*amount;
            if (*w-target).abs()<0.15{*w=target;}
        }
        self.offset.tick(dt);
    }
    pub fn items(&self,y:f32)->impl Iterator<Item=(usize,crate::ui::Plate,f32)>+'_{
        let mut x=DECK_LEFT-self.offset.pos;
        self.widths.iter().enumerate().map(move |(i,&w)|{
            let p=crate::ui::Plate::top(x,y,w,CARD_HEIGHT);
            x+=w+GAP;
            (i,p,(w-NARROW)/(EXPANDED-NARROW))
        })
    }
}
pub fn idle_position()->Vec2{vec2(-500.,-500.)}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn inertia_across_frame_rates(){
        for hz in [30,60,90,144]{
            let mut s=Scroll::default();s.start();
            let dt=1./hz as f32;
            for _ in 0..hz/2{s.drag(264.*dt,dt,5000.);}
            s.release(5000.,0.40,LIST_STEP);
            assert!((s.target()-3.*LIST_STEP).abs()<0.01);
            for _ in 0..hz*3{s.tick(dt);}
            assert!(!s.moving());
            assert_eq!(s.pos,3.*LIST_STEP);
        }
    }
    #[test]
    fn scroll_does_not_select_chapter_or_wrap(){
        let mut deck=Deck::default();
        deck.reset(0,36);deck.open(1,false);
        for _ in 0..120{deck.tick(1,36,0.016);}
        assert!(deck.offset.pos.abs()<0.1);
        deck.offset.start();deck.offset.drag(405.,0.10,deck.limit());
        deck.offset.release(deck.limit(),0.40,0.);
        for _ in 0..200{deck.tick(1,36,0.016);}
        assert_eq!(deck.focus,1);
        assert!(deck.offset.pos>405.);
        assert!(deck.items(CARD_TOP).filter(|(_,_,v)|*v>0.9).count()==1);
        deck.open(35,true);
        assert!(deck.offset.target()<=deck.limit());
    }
}
