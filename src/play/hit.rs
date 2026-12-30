//! Shared 60 Hz hit animation for chart play and the latency preview.
//! The 30 cells have a common pivot. Trimming them individually makes the
//! opening disc pop to the full size of the final diamond.
use macroquad::prelude::*;
use serde::{Deserialize,Serialize};
use std::cell::OnceCell;

const FILE: &str="assets/fx/hit-1.6.11.png";
const COLUMNS:usize=6;
const ROWS:usize=5;
const FPS:f32=60.;
pub const DURATION:f32=(COLUMNS*ROWS) as f32/FPS;
pub const CALIBRATION_NOTE_WIDTH:f32=195.;
const PERFECT:Color=Color::new(1.,0.925,0.63,1.);
const GOOD:Color=Color::new(0.70,0.88,1.,1.);

#[derive(Default,Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
pub enum HitStyle {
    #[default]
    Classic,
    Square,
}

struct Atlas {
    texture:Texture2D,
    cell:f32,
}

impl Atlas {
    fn load()->Option<Self>{
        let bytes=std::fs::read(FILE).ok()?;
        let mut image=Image::from_file_with_format(&bytes,None).ok()?;
        let w=usize::from(image.width);
        let h=usize::from(image.height);
        if w==0||!w.is_multiple_of(COLUMNS)||w*ROWS!=h*COLUMNS {
            eprintln!("Invalid hit sheet {w}x{h}. Expected 6 × 5 square cells.");
            return None;
        }
        crate::skin::blend::prepare_rgba(&mut image.bytes);
        let texture=Texture2D::from_image(&image);
        texture.set_filter(FilterMode::Linear);
        Some(Self{texture,cell:(w/COLUMNS) as f32})
    }
}

thread_local! {
    static CLASSIC:OnceCell<Option<Atlas>>=const{OnceCell::new()};
    static SQUARE:OnceCell<[Vec<Option<Texture2D>>;2]>=const{OnceCell::new()};
}

fn load_square()->[Vec<Option<Texture2D>>;2]{
    ["perfect","great"].map(|prefix|(80..=107)
        .map(|i| super::render::texture(&format!("{prefix}_{i:05}"))).collect())
}

fn frame(elapsed:f32)->Option<usize>{
    if !(0.0..DURATION).contains(&elapsed){return None;}
    Some((elapsed*FPS).floor() as usize)
}

fn region(frame:usize,cell:f32)->Rect{
    Rect::new((frame%COLUMNS) as f32*cell,(frame/COLUMNS) as f32*cell,cell,cell)
}

impl HitStyle {
    pub fn preload(self){
        match self{
            Self::Classic=>CLASSIC.with(|bank| {
                if bank.get_or_init(Atlas::load).is_none(){
                    eprintln!("Using square effects instead of {FILE}");
                    Self::Square.preload();
                }
            }),
            Self::Square=>SQUARE.with(|bank| {bank.get_or_init(load_square);})
        }
    }

    /// 'note_width' is the unhighlighted note size, in the 1600x900 scene.
    pub fn draw(self,center:Vec2,note_width:f32,age:f32,perfect:bool,seed:u32){
        crate::skin::blend::draw(||self.draw_prepared(center,note_width,age,perfect,seed));
    }

    pub(super) fn draw_prepared(self,center:Vec2,note_width:f32,age:f32,perfect:bool,seed:u32){
        let Some(idx)=frame(age) else{return;};
        if self==Self::Classic{
            let drawn=CLASSIC.with(|bank|{
                let Some(sheet)=bank.get_or_init(Atlas::load) else{return false;};
                let color=if perfect{PERFECT}else{GOOD};
                let side=note_width*1.6;
                let pos=center-Vec2::splat(side*0.5);
                draw_texture_ex(&sheet.texture,pos.x,pos.y,color,DrawTextureParams{
                    source:Some(region(idx,sheet.cell)),
                    dest_size:Some(Vec2::splat(side)),
                    ..Default::default()
                });
                particles(center,side,age/DURATION,color,seed);
                true
            });
            if drawn{return;}
        }
        SQUARE.with(|bank|{
            let frames=&bank.get_or_init(load_square)[usize::from(!perfect)];
            if let Some(Some(tex))=frames.get(idx){
                super::render::sprite(tex,center,Vec2::splat(note_width*1.44),0.,WHITE);
            }
        });
    }
}

// Four small squares launch separately from the animation sheet. Their
// direction must not change when a frame is repeated, skipped or paused.
fn particles(center:Vec2,side:f32,t:f32,color:Color,seed:u32){
    let size=side*0.109*(1.-(1.-t).powi(8));
    let radius=side*0.808*(1.-(1.-t).powi(5));
    let alpha=(1.-t*t).min((1.-t)*1.7);
    let mut state=seed;
    for _ in 0..4{
        state=state.wrapping_mul(1664525).wrapping_add(1013904223);
        let angle=(state>>8) as f32*(std::f32::consts::TAU/16777216.);
        let position=center+Vec2::from_angle(angle)*radius-Vec2::splat(size/2.);
        draw_rectangle(position.x,position.y,size,size,color.with_alpha(alpha));
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn thirty_fixed_cells_with_no_wrap(){
        for i in 0..COLUMNS*ROWS{
            let id=frame((i as f32+0.3)/FPS).unwrap();
            assert_eq!(id,i);
            let r=region(id,256.);
            assert_eq!(r.x+128.,(i%6) as f32*256.+128.);
            assert_eq!(r.y+128.,(i/6) as f32*256.+128.);
            assert!(r.right()<=1536.&&r.bottom()<=1280.);
        }
        assert_eq!(frame(-0.0001),None);
        assert_eq!(frame(0.4999),Some(29));
        assert_eq!(frame(DURATION),None);
        assert_eq!(frame(f32::NAN),None);
    }
}
