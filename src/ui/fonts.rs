//! A bounded set of atlas pages. The family owns the outline data and only
//! rasterizes glyphs that have actually been used by the current UI.
use crate::typeface::Family;
use ab_glyph::{Font as _, GlyphId};
use macroquad::prelude::*;
use std::collections::HashMap;

const SIDE: usize = 1024;
const PAGES: usize = 6;
type Key = (usize, u16, u16);

#[derive(Clone, Copy, Default)]
struct Glyph {
    offset: Vec2,
    src: Rect,
    page: usize,
}

struct Sheet {
    texture: Texture2D,
    x: usize, y: usize, row: usize,
}

impl Sheet {
    fn new() -> Self {
        let texture = Texture2D::from_image(&Image::gen_image_color(
            SIDE as u16, SIDE as u16, Color::new(1., 1., 1., 0.),
        ));
        texture.set_filter(FilterMode::Linear);
        Self { texture, x: 1, y: 1, row: 0 }
    }

    fn alloc(&mut self, w: usize, h: usize) -> Option<Rect> {
        if self.x+w+1>SIDE {
            self.y+=self.row+2;
            self.x=1;
            self.row=0;
        }
        if self.y+h+1>SIDE { return None; }
        let rect=Rect::new(self.x as f32,self.y as f32,w as f32,h as f32);
        self.x+=w+2;
        self.row=self.row.max(h);
        Some(rect)
    }
}

pub(crate) struct Fonts {
    pub family: Family,
    glyphs: HashMap<Key, Glyph>,
    sheets: Vec<Sheet>,
    current: usize,
}

impl Fonts {
    pub fn new() -> Self {Self::with_family(Family::noto())}

    pub fn with_family(family: Family) -> Self {
        Self {family,glyphs:HashMap::new(),sheets:vec![],current:0}
    }

    fn glyph(&mut self, key:Key) -> Glyph {
        if let Some(&g)=self.glyphs.get(&key){return g;}
        let glyph=self.rasterize(key).unwrap_or_default();
        self.glyphs.insert(key,glyph);
        glyph
    }

    fn rasterize(&mut self, (face,id,px):Key) -> Option<Glyph> {
        let font=&self.family.fonts[face];
        // ab_glyph expects ascender-to-descender height. The UI measures
        // sizes in ems, independently of the face's line-height settings.
        let scale=px as f32*font.height_unscaled()/font.units_per_em()?;
        let outline=font.outline_glyph(GlyphId(id).with_scale(scale))?;
        let b=outline.px_bounds();
        let (w,h)=(b.width() as usize,b.height() as usize);
        if w==0 || h==0 || w>SIDE-2 || h>SIDE-2 {return None;}
        if self.sheets.is_empty(){self.sheets.push(Sheet::new());}
        let slot=if let Some(r)=self.sheets[self.current].alloc(w,h){r}else{
            self.current=(self.current+1)%PAGES;
            if self.sheets.len()==self.current {self.sheets.push(Sheet::new());}
            else {
                self.glyphs.retain(|_,glyph|glyph.page!=self.current);
                self.sheets[self.current]=Sheet::new();
            }
            self.sheets[self.current].alloc(w,h)?
        };
        let mut bytes=vec![255;4*w*h];
        outline.draw(|x,y,coverage| {
            bytes[4*(x as usize+w*y as usize)+3]=(coverage*255.+0.5) as u8;
        });
        let image=Image{width:w as u16,height:h as u16,bytes};
        self.sheets[self.current].texture.update_part(&image,slot.x as i32,slot.y as i32,w as i32,h as i32);
        Some(Glyph{offset:vec2(b.min.x,b.min.y),src:slot,page:self.current})
    }

    fn layout(&self, s:&str, size:f32, role:usize, mut place:impl FnMut(usize,GlyphId,f32))->f32 {
        let mut last=None;
        let mut x=0.;
        for ch in s.chars() {
            let face=self.family.resolve(role,ch);
            let font=&self.family.fonts[face];
            let id=font.glyph_id(ch);
            let scale=size/font.units_per_em().unwrap_or(1000.);
            if let Some((prev_face,prev_id))=last && prev_face==face {
                x+=font.kern_unscaled(prev_id,id)*scale;
            }
            place(face,id,x);
            x+=font.h_advance_unscaled(id)*scale;
            last=Some((face,id));
        }
        x
    }

    pub fn width(&self,s:&str,size:f32)->f32 {self.layout(s,size,0,|_,_,_|{})}

    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self,s:&str,at:Vec2,size:f32,limit:f32,align:f32,role:usize,tint:Color,rotation:f32) {
        if s.is_empty() || tint.a<0.001 || size<=0. || limit<=0. {return;}
        let px=height(size);
        let mut run=Vec::with_capacity(s.len().min(1024));
        let width=self.layout(s,px as f32,role,|face,id,x|run.push(((face,id.0,px),x)));
        let scale=(size/px as f32).min(limit/width.max(1.));
        let (mut lo,mut hi)=(f32::INFINITY,f32::NEG_INFINITY);
        for &(key,_) in &run {
            let glyph=self.glyph(key);
            if glyph.src.h>0. {
                lo=lo.min(glyph.offset.y);
                hi=hi.max(glyph.offset.y+glyph.src.h);
            }
        }
        if !lo.is_finite(){return;}
        let origin=at-vec2(width*align,(lo+hi)*0.5)*scale;
        for (key,x) in run {
            let glyph=self.glyph(key);
            if glyph.src.h==0. {continue;}
            let p=origin+(vec2(x,0.)+glyph.offset)*scale;
            draw_texture_ex(&self.sheets[glyph.page].texture,p.x,p.y,tint,DrawTextureParams{
                dest_size:Some(vec2(glyph.src.w,glyph.src.h)*scale),
                source:Some(glyph.src),rotation,pivot:Some(at),..Default::default()
            });
        }
    }
}

fn height(size:f32)->u16 {
    // Quantize zoomed labels to keep animations from exhausting the atlas.
    const STEPS: [u16;16]=[16,20,24,28,32,36,40,44,48,54,60,66,76,90,112,140];
    STEPS.into_iter().find(|&p|p as f32>=size*1.2).unwrap_or(140)
}

