//! Bounded glyph pages. Community lists and dynamic RPE labels may introduce
//! many new glyphs. Never resize (or repack) an atlas that is being drawn.
use macroquad::prelude::*;
use fontdue::{Font,Metrics};
use std::{collections::HashMap,fs};

const SIDE:usize=1024;
const PAGES:usize=6;
type Key=(usize,char,u16);
#[derive(Clone)]
struct Glyph{
    metrics:Metrics,
    src:Rect,
    page:usize,
}
struct Sheet{
    texture:Texture2D,
    x:usize,y:usize,row:usize,
}
impl Sheet{
    fn new()->Self{
        let texture=Texture2D::from_image(&Image::gen_image_color(SIDE as u16,SIDE as u16,Color::new(1.,1.,1.,0.)));
        texture.set_filter(FilterMode::Linear);
        Self{texture,x:1,y:1,row:0}
    }
    fn alloc(&mut self,w:usize,h:usize)->Option<Rect>{
        if w+2>SIDE||h+2>SIDE{return None;}
        if self.x+w+1>SIDE{self.y+=self.row+2;self.x=1;self.row=0;}
        if self.y+h+1>SIDE{return None;}
        let rect=Rect::new(self.x as f32,self.y as f32,w as f32,h as f32);
        self.x+=w+2;self.row=self.row.max(h);
        Some(rect)
    }
}

pub(super) struct Fonts {
    faces:[Font;3],
    glyphs:HashMap<Key,Glyph>,
    sheets:Vec<Sheet>,
    current:usize,
}
impl Fonts{
    pub fn new()->Self{
        let faces=["regular","medium","bold"].map(|name|{
            let bytes=fs::read(format!("assets/font/{name}.ttf")).expect("missing assets/font");
            Font::from_bytes(bytes,fontdue::FontSettings::default()).expect("font data")
        });
        Self{faces,glyphs:HashMap::new(),sheets:vec![Sheet::new()],current:0}
    }
    fn glyph(&mut self,key:Key)->Glyph{
        if let Some(g)=self.glyphs.get(&key){return g.clone();}
        let (face,ch,px)=key;
        let (m,data)=self.faces[face].rasterize(ch,px as f32);
        let mut g=Glyph{metrics:m,src:Rect::default(),page:self.current};
        if m.width>0&&m.height>0&&m.width+2<=SIDE&&m.height+2<=SIDE{
            let slot=if let Some(r)=self.sheets[self.current].alloc(m.width,m.height){r}else{
                self.current=(self.current+1)%PAGES;
                if self.current==self.sheets.len(){self.sheets.push(Sheet::new());}
                else{
                    self.glyphs.retain(|_,v|v.page!=self.current);
                    self.sheets[self.current]=Sheet::new();
                }
                self.sheets[self.current].alloc(m.width,m.height).unwrap()
            };
            let image=Image{width:m.width as u16,height:m.height as u16,bytes:data.into_iter().flat_map(|alpha|[255,255,255,alpha]).collect()};
            self.sheets[self.current].texture.update_part(&image,slot.x as i32,slot.y as i32,m.width as i32,m.height as i32);
            g.src=slot;g.page=self.current;
        }
        self.glyphs.insert(key,g.clone());g
    }
    fn metrics(&self,face:usize,c:char,px:u16)->Metrics{
        self.glyphs.get(&(face,c,px)).map_or_else(||self.faces[face].metrics(c,px as f32),|v|v.metrics)
    }
    /// Delay rasterizing until drawing, so clipping a long title does not
    /// allocate glyphs for the portion that isn't shown.
    pub fn width(&self,s:&str,size:f32)->f32{
        let px=height(size);
        s.chars().map(|c|self.metrics(0,c,px).advance_width*size/px as f32).sum()
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self,s:&str,at:Vec2,size:f32,limit:f32,align:f32,face:usize,tint:Color,rotation:f32){
        if s.is_empty()||tint.a<0.001||size<=0.||limit<=0.{return;}
        let px=height(size);
        let kerning=|font:&Font,left:Option<char>,right:char|left.and_then(|c|font.horizontal_kern(c,right,px as f32)).unwrap_or(0.);
        let mut last=None;
        let mut width=0.;
        let mut low=i32::MAX;
        let mut high=i32::MIN;
        for ch in s.chars(){
            let m=self.metrics(face,ch,px);
            width+=m.advance_width+kerning(&self.faces[face],last,ch);
            last=Some(ch);
            low=low.min(m.ymin);high=high.max(m.ymin+m.height as i32);
        }
        let scale=(size/px as f32).min(limit/width.max(1.));
        let mut cursor=-width*align;
        let baseline=(low+high) as f32*0.5;
        last=None;
        for ch in s.chars(){
            let g=self.glyph((face,ch,px));
            cursor+=kerning(&self.faces[face],last,ch);last=Some(ch);
            let m=g.metrics;
            if g.src.w>0.&&g.src.h>0.{
                let p=at+vec2(cursor+m.xmin as f32,baseline-m.ymin as f32-g.src.h)*scale;
                draw_texture_ex(&self.sheets[g.page].texture,p.x,p.y,tint,DrawTextureParams{
                    dest_size:Some(vec2(g.src.w,g.src.h)*scale),source:Some(g.src),rotation,pivot:Some(at),..Default::default()
                });
            }
            cursor+=m.advance_width;
        }
    }
}
fn height(size:f32)->u16{
    // Avoid rasterizing a different set of Chinese glyphs on each animation frame.
    let steps=[16,20,24,28,32,36,40,44,48,54,60,66,76,90,112,140];
    steps.into_iter().find(|&s|s as f32>=size).unwrap_or(140)
}

