//! Shared logical layout and hit tests. The playfield is 1600 × 900.
//! Tablet menus reveal more of the scroll regions without stretching art.
use macroquad::prelude::*;
use std::{cell::RefCell, collections::HashMap, fs};
mod trigrid;
pub(crate) mod fonts;
pub use trigrid::TriGrid;
pub mod play_area;

pub const W: f32 = 1600.;
pub const H: f32 = 900.;
/// Screen-space x moves left by tan(15°) for every unit down the y axis.
pub const LEAN:f32=0.267_949_2;
pub const fn slant(h:f32)->f32{h*LEAN}

/// One parallelogram for drawing, masking, hover, press and release.
/// x is the position of its left edge at mid-height, w is the row width.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Plate { pub x:f32,pub y:f32,pub w:f32,pub h:f32 }
impl Plate {
    pub const fn new(x:f32,y:f32,w:f32,h:f32)->Self{Self{x,y,w,h}}
    pub const fn top(x:f32,y:f32,w:f32,h:f32)->Self{Self::new(x-slant(h*0.5),y,w,h)}
    pub fn cx(self)->f32{self.x+self.w/2.}
    pub fn cy(self)->f32{self.y+self.h/2.}
    pub fn left(self,y:f32)->f32{self.x+slant(self.cy()-y)}
    pub fn contains(self,p:Vec2)->bool{
        (self.y..self.y+self.h).contains(&p.y) && (0.0..self.w).contains(&(p.x-self.left(p.y)))
    }
    pub fn hover(self)->bool{self.contains(mouse())}
    pub fn clicked(self)->bool{activated(|p|self.contains(p))}
    pub fn row(self,y:f32,h:f32)->Self{Self::new(self.left(y+h*0.5),y,self.w,h)}
    pub fn col(self,dx:f32,w:f32)->Self{Self::new(self.x+dx,self.y,w,self.h)}
    pub fn offset(self,x:f32,y:f32)->Self{Self::new(self.x+x,self.y+y,self.w,self.h)}
    pub fn fill(self,c:Color){quad(self.x,self.y,self.w,self.h,slant(self.h),c)}
    pub fn shade(self,top:Color,bottom:Color){gradient(self.x,self.y,self.w,self.h,slant(self.h),top,bottom)}
    pub fn cover(self,name:&str,tint:Color){cover(name,self.x,self.y,self.w,self.h,slant(self.h),tint)}
    pub fn shadow(self,spread:f32,strength:f32){
        // Outside strips also work when the panel itself is translucent.
        for i in 1..=8 {
            let d=spread*i as f32/8.;
            let c=a(BLACK,strength*(1.-i as f32/9.).powi(2)*0.36);
            Self::new(self.x-d,self.y-d*0.65,self.w+2.*d,self.h+2.*d).fill(c);
        }
    }
    pub fn caption(self,text:&str,px:f32,c:Color){middle(text,self.cx(),self.cy(),px,self.w-10.,c);}
}
pub const INK: Color = color_u8!(28, 31, 38, 255);
pub const BLUE: Color = color_u8!(118, 219, 255, 255);
pub const SUN: Color = color_u8!(255, 227, 141, 255);
thread_local!{
    static PAGE_ALPHA:std::cell::Cell<f32>=const{std::cell::Cell::new(1.)};
    static PANEL_ZOOM:std::cell::Cell<f32>=const{std::cell::Cell::new(1.)};
}
/// Draw a whole page with one opacity multiplier. Every helper below fades
/// its tint, so a page being cross-faded keeps its internal layering.
pub fn with_alpha<T>(alpha:f32,f:impl FnOnce()->T)->T{
    let prev=PAGE_ALPHA.replace(alpha.clamp(0.,1.));
    let out=f();
    PAGE_ALPHA.set(prev);
    out
}
pub fn fade(c:Color)->Color{
    let k=PAGE_ALPHA.with(|v|v.get());
    if k>=0.999{return c;}
    a(c,k)
}
/// Translate everything drawn inside `f` horizontally, like a page sliding
/// between two tabs. Hit tests keep using the logical (unshifted) layout.
pub fn shifted(offset:Vec2,f:impl FnOnce()){
    if offset.x==0.&&offset.y==0.{f();return;}
    let mut cam=camera();
    cam.target-=offset;
    set_camera(&cam);
    f();
    set_camera(&camera());
}
/// Uniform scale about the centre of the menu. Keep the panel's input and
/// scissor in the same coordinate system as its geometry during the tween.
pub fn panel_zoom<T>(scale:f32,draw:impl FnOnce()->T)->T{
    if (scale-1.).abs()<0.0001{return draw();}
    let mut cam=camera();
    let center=cam.target;
    let prev=PANEL_ZOOM.replace(scale);
    let saved=GESTURE.with_borrow_mut(|g|{
        let saved=(g.start,g.last,g.drag);
        g.start=center+(g.start-center)/scale;
        g.last=center+(g.last-center)/scale;
        g.drag/=scale;
        saved
    });
    cam.zoom*=scale;
    set_camera(&cam);
    let result=draw();
    set_camera(&camera());
    GESTURE.with_borrow_mut(|g|{(g.start,g.last,g.drag)=saved;});
    PANEL_ZOOM.set(prev);
    result
}
pub fn a(mut c:Color, alpha:f32)->Color { c.a *= alpha.clamp(0.,1.); c }
pub fn ease(t:f32)->f32 {1.-(1.-t.clamp(0.,1.)).powi(3)}
pub fn smooth(t:f32)->f32{let u=t.clamp(0.,1.);u*u*(3.-2.*u)}
#[derive(Clone,Copy,Default,PartialEq)]
pub enum Layout{#[default] Wide,Center,Top,Play}
thread_local!{
    static LAYOUT:std::cell::Cell<Layout>=const{std::cell::Cell::new(Layout::Wide)};
}
pub fn set_layout(mode:Layout){LAYOUT.set(mode);}
pub fn layout()->Layout{LAYOUT.get()}
pub fn tablet()->f32{
    if matches!(layout(),Layout::Wide|Layout::Play){return 0.;}
    ((screen_height()/screen_width().max(1.)*W-H)/298.).clamp(0.,1.)
}
/// Logical canvas covering the whole window at the 1600x900 design scale.
/// The 16:9 composition stays centred; wider or taller windows receive extra
/// canvas instead of letterbox bars. Content can anchor to `bounds()` edges.
fn fill_bounds_for(sw:f32,sh:f32)->Rect{
    let aspect=sw.max(1.)/sh.max(1.);
    if aspect>=W/H{
        let w=H*aspect;
        Rect::new((W-w)*0.5,0.,w,H)
    }else{
        let h=W/aspect;
        Rect::new(0.,(H-h)*0.5,W,h)
    }
}
fn fill_bounds()->Rect{fill_bounds_for(screen_width(),screen_height())}
/// Chart coordinates use a 1600×900 design space. Wide screens keep that
/// 16:9 playfield centered, but screens taller than 16:9 (iPad 4:3, square,
/// portrait) use their full height so normalized chart positions—especially
/// judge-line offsets—keep the same screen ratio. Chart content outside the
/// old 16:9 area is still drawn; only its vertical mapping is adjusted here.
fn chart_scale_for(b:Rect)->Vec2{vec2(1.,(b.h/H).max(1.))}
/// Phira's chart aspect rule: devices wider than the chart keep its native
/// aspect (letterboxed around the centred chart area), while narrower devices
/// stretch the chart to fill. `force` always keeps the native aspect instead
/// of stretching. The returned scale maps the chart's 1600x900 data space into
/// the visible chart area inside `b`.
pub fn chart_scale_for_aspect(b:Rect,aspect:f32,force:bool)->Vec2{
    let base=W/H;
    let aspect=if aspect.is_finite()&&aspect>0.05{aspect.clamp(0.1,10.)}else{base};
    let device=(b.w.max(1.)/b.h.max(1.)).max(1e-6);
    let effective=if force{aspect}else{aspect.min(device)};
    let (width,height)=if device>=effective{(b.h*effective,b.h)}else{(b.w,b.w/effective)};
    vec2(width/W,height/H)
}
pub fn chart_scale()->Vec2{chart_scale_for(bounds())}
#[cfg(test)]
thread_local!{
    /// Headless unit tests have no window; they keep the historical
    /// 1600x900 design canvas unless a test explicitly supplies another.
    static TEST_CANVAS:std::cell::Cell<Option<Rect>>=const{std::cell::Cell::new(Some(Rect{x:0.,y:0.,w:W,h:H}))};
}
#[cfg(test)]
pub fn set_test_canvas(rect:Option<Rect>){TEST_CANVAS.with(|c|c.set(rect));}
pub fn bounds()->Rect{
    #[cfg(test)]
    if let Some(rect)=TEST_CANVAS.with(|c|c.get()){return rect;}
    if let Some(frame)=play_area::current(){return frame.canvas;}
    let b=fill_bounds();
    let aspect=screen_width().max(1.)/screen_height().max(1.);
    // The tuned tablet crop/scale is kept for landscape tablet ratios. For
    // square/portrait windows the plain centred canvas preserves the full
    // settings column width instead of clipping its left edge.
    if layout()==Layout::Top && aspect>=4./3.{
        let k=tablet();
        let scale=1.+0.059*k;
        Rect::new(-62.*k,0.,b.w/scale,b.h/scale)
    }else if layout()==Layout::Top{
        // Keep the settings header at the top on square/portrait windows.
        Rect::new(0.,0.,b.w,b.h)
    }else{
        b
    }
}
pub fn top()->f32{bounds().y}
pub fn bottom()->f32{let b=bounds();b.y+b.h}
/// Right edge of the current logical canvas.
pub fn canvas_right()->f32{let b=bounds();b.x+b.w}
pub fn center_x()->f32{bounds().center().x}
/// Menus use the full window. Gameplay uses the same viewport for touch
/// coordinates, rendering, the noise overlay and pause captures.
pub fn camera()->Camera2D {
    let b=bounds();
    // Positive zoom on screen maps the top-left of the viewport to (0,0).
    let mut cam=Camera2D{zoom:vec2(2./b.w,2./b.h),target:b.center(),..Default::default()};
    cam.viewport=Some((0,0,screen_width().round().max(1.) as i32,screen_height().round().max(1.) as i32));
    if let Some(frame)=play_area::current(){cam.viewport=Some(frame.gpu_viewport());}
    cam
}
pub fn point(x:f32,y:f32)->Vec2 {
    if let Some(f)=play_area::current(){return f.point(vec2(x,y));}
    camera().screen_to_world(vec2(x,y))
}
pub fn mouse()->Vec2 {GESTURE.with_borrow(|g|g.last)}
pub fn hover(x:f32,y:f32,w:f32,h:f32)->bool{ Rect::new(x,y,w,h).contains(mouse()) }
#[derive(Default)]
struct Gesture { start:Vec2, last:Vec2, moved:f32, consumed:bool, drag:Vec2, down:bool, pressed:bool, released:bool, valid:bool }
// Fingers jitter more than a mouse. The canvas is scaled from 1600×900, so
// 22 logical pixels is roughly 9–10 device points on a typical phone.
const CLICK_SLOP:f32=if cfg!(any(target_os="android",target_os="ios")){22.}else{9.};
impl Gesture {
    fn sample(&mut self,m:Vec2,down:bool,pressed:bool,released:bool) {
        self.consumed=false;
        self.drag=Vec2::ZERO;
        self.down=down;
        self.pressed=pressed;
        self.released=released;
        if pressed {
            self.start=m; self.last=m; self.moved=0.; self.valid=true;
        }
        if (down || released) && self.valid {
            let old=self.moved;
            self.moved=self.moved.max(self.start.distance(m));
            if self.moved>CLICK_SLOP {self.drag=m-if old<=CLICK_SLOP {self.start}else{self.last};}
        }
        if !down && !released{self.valid=false;}
        self.last=m;
    }
    fn click(&mut self,inside:impl Fn(Vec2)->bool)->bool{
        if self.released && self.valid && !self.consumed && self.moved<=CLICK_SLOP && inside(self.start) && inside(self.last) {
            self.consumed=true;true
        }else{false}
    }
}
thread_local! {
    static GESTURE:RefCell<Gesture> = RefCell::default();
    static CACHE:RefCell<Cache> = RefCell::new(Cache::new());
}
pub fn begin() {
    play_area::refresh();
    let (x,y)=mouse_position();
    begin_pointer(point(x,y),is_mouse_button_down(MouseButton::Left),
        is_mouse_button_pressed(MouseButton::Left),is_mouse_button_released(MouseButton::Left));
}
pub fn begin_pointer(m:Vec2,down:bool,pressed:bool,released:bool){
    set_camera(&camera());
    GESTURE.with_borrow_mut(|g|g.sample(m,down,pressed,released));
}
pub fn drag()->Vec2 {GESTURE.with_borrow(|g|g.drag)}
pub fn pointer_start()->Vec2{GESTURE.with_borrow(|g|g.start)}
pub fn pressed()->bool{GESTURE.with_borrow(|g|g.pressed)}
pub fn down()->bool{GESTURE.with_borrow(|g|g.down)}
pub fn released()->bool{GESTURE.with_borrow(|g|g.released)}
pub fn cancel_pointer(){GESTURE.with_borrow_mut(|g|{g.consumed=true;g.valid=false;g.drag=Vec2::ZERO;});}
pub fn activated(inside:impl Fn(Vec2)->bool)->bool{
    GESTURE.with_borrow_mut(|g|g.click(inside))
}
pub fn clicked(x:f32,y:f32,w:f32,h:f32)->bool {
    activated(|p|Rect::new(x,y,w,h).contains(p))
}
pub fn hit()->bool {let b=bounds();clicked(b.x,b.y,b.w,b.h)||key(KeyCode::Enter)||key(KeyCode::Space)}
pub fn key(k:KeyCode)->bool {is_key_pressed(k)}
pub fn escape()->bool{key(KeyCode::Escape)||cfg!(target_os="android")&&key(KeyCode::Back)||is_mouse_button_pressed(MouseButton::Right)}
pub fn step()->i32{
    let wheel=mouse_wheel();
    if key(KeyCode::Up)||key(KeyCode::Left)||wheel.1>0.||wheel.0<0.{-1}
    else if key(KeyCode::Down)||key(KeyCode::Right)||wheel.1<0.||wheel.0>0.{1}else{0}
}
struct Cache { fonts:fonts::Fonts, textures:HashMap<String,(Texture2D,u64)>, clock:u64, pixels:u64 }
impl Cache {
    fn new()->Self{
        let fonts=fonts::Fonts::new();
        Self {fonts,textures:HashMap::new(),clock:0,pixels:0}
    }
    fn texture(&mut self, name:&str)->Texture2D {
        self.clock+=1;
        if let Some((tex,last))=self.textures.get_mut(name){ *last=self.clock;return tex.clone(); }
        let source=name.strip_prefix('~').unwrap_or(name);
        let path=if source.contains('/')||source.contains('\\') {source.to_owned()}else{format!("assets/ui/{source}.png")};
        let tex=if source.is_empty(){Texture2D::from_rgba8(1,1,&[0,0,0,255])}else{match fs::read(&path).ok().and_then(|b|::image::load_from_memory(&b).ok()){
            Some(img)=>{
                let img=if source!=name {
                    // The menu uses a much wider blur than gameplay. Cache a
                    // reduced version per illustration, including replacement art.
                    img.resize_exact(48,26,::image::imageops::FilterType::Triangle).blur(2.5).into_rgba8()
                }else{img.into_rgba8()};
                Texture2D::from_rgba8(img.width() as u16,img.height() as u16,&img)
            }
            None=>{eprintln!("Image missing: {path}");Texture2D::from_rgba8(1,1,&[41,53,69,255])}
        }};
        tex.set_filter(FilterMode::Linear);
        self.pixels+=(tex.width()*tex.height()) as u64;
        while self.pixels>60_000_000 && self.textures.len()>18 {
            let victim=self.textures.iter().min_by_key(|e|e.1.1).unwrap().0.clone();
            let old=self.textures.remove(&victim).unwrap().0;
            self.pixels-=(old.width()*old.height()) as u64;
        }
        self.textures.insert(name.into(),(tex.clone(),self.clock));
        tex
    }
}
pub fn texture(name:&str)->Texture2D { CACHE.with_borrow_mut(|c|c.texture(name)) }
pub(crate) fn reset_assets(){CACHE.with_borrow_mut(|c|*c=Cache::new());}
/// A captured frame has already been composited against an opaque backdrop.
/// The back buffer's alpha is not a second transparency mask.
pub(crate) fn opaque_frame()->Image{
    let mut image=get_screen_data();
    for px in image.bytes.chunks_exact_mut(4){px[3]=255;}
    image
}

pub(crate) fn set_font(family:crate::typeface::Family) {
    // A family switch also invalidates the old glyph IDs and atlas pages.
    CACHE.with_borrow_mut(|c| c.fonts=fonts::Fonts::with_family(family));
}

#[allow(clippy::too_many_arguments)]
fn text_at(s:&str,x:f32,y:f32,size:f32,w:f32,align:f32,face:usize,c:Color){
    CACHE.with_borrow_mut(|cache|cache.fonts.draw(s,vec2(x,y),size,w,align,face,fade(c),0.));
}
pub fn rotated_label(s:&str,pos:Vec2,size:f32,width:f32,angle:f32,c:Color){
    CACHE.with_borrow_mut(|cache|cache.fonts.draw(s,pos,size,width,0.5,0,fade(c),angle));
}
pub fn label(s:&str,x:f32,y:f32,size:f32,c:Color){text_at(s,x,y,size,5000.,0.,0,c)}
pub fn center(s:&str,x:f32,y:f32,size:f32,c:Color){text_at(s,x,y,size,5000.,0.5,0,c)}
pub fn right(s:&str,x:f32,y:f32,size:f32,c:Color){text_at(s,x,y,size,5000.,1.,0,c)}
pub fn fit(s:&str,x:f32,y:f32,size:f32,w:f32,c:Color){text_at(s,x,y,size,w,0.,0,c)}
pub fn text_width(s:&str,size:f32)->f32{CACHE.with_borrow(|cache|cache.fonts.width(s,size))}
/// Use a readable minimum size for labels that can contain arbitrary titles.
pub fn trimmed(s:&str,x:f32,y:f32,size:f32,w:f32,c:Color){
    let width=|text:&str| CACHE.with_borrow(|cache|cache.fonts.width(text,size));
    if width(s)<=w*1.27 {fit(s,x,y,size,w,c);return;}
    let mut short=String::new();
    let room=w*1.27-width("…");
    let mut used=0.;
    for ch in s.chars(){
        used+=width(ch.encode_utf8(&mut [0;4]));
        if used>room{break;}
        short.push(ch);
    }
    short.push('…');fit(&short,x,y,size,w,c);
}
pub fn middle(s:&str,x:f32,y:f32,size:f32,w:f32,c:Color){text_at(s,x,y,size,w,0.5,0,c)}
pub fn title(s:&str,x:f32,y:f32,size:f32,w:f32,c:Color){text_at(s,x,y,size,w,0.,1,c)}
pub fn num(s:&str,x:f32,y:f32,size:f32,c:Color){text_at(s,x,y,size,5000.,0.,2,c)}
pub fn quad(x:f32,y:f32,w:f32,h:f32,slant:f32,c:Color){gradient(x,y,w,h,slant,c,c)}
pub fn horizontal_fade(x:f32,y:f32,w:f32,h:f32,left:Color,right:Color){
    let (left,right)=(fade(left),fade(right));
    draw_mesh(&Mesh{vertices:vec![
        Vertex::new(x,y,0.,0.,0.,left),Vertex::new(x+w,y,0.,1.,0.,right),
        Vertex::new(x+w,y+h,0.,1.,1.,right),Vertex::new(x,y+h,0.,0.,1.,left)],
        indices:vec![0,1,2,0,2,3],texture:None});
}
pub fn gradient(x:f32,y:f32,w:f32,h:f32,slant:f32,top:Color,bottom:Color){
    let (top,bottom)=(fade(top),fade(bottom));
    let s=slant*0.5;
    draw_mesh(&Mesh { vertices:vec![
        Vertex::new(x+s,y,0.,0.,0.,top),Vertex::new(x+w+s,y,0.,1.,0.,top),
        Vertex::new(x+w-s,y+h,0.,1.,1.,bottom),Vertex::new(x-s,y+h,0.,0.,1.,bottom)],
        indices:vec![0,1,2,0,2,3],texture:None });
}
pub fn image(name:&str,x:f32,y:f32,w:f32,h:f32,tint:Color){ cover(name,x,y,w,h,0.,tint); }
pub fn cover(name:&str,x:f32,y:f32,w:f32,h:f32,slant:f32,tint:Color){
    let tex=texture(name);
    cover_texture(tex,x,y,w,h,slant,tint);
}
pub fn cover_texture(tex:Texture2D,x:f32,y:f32,w:f32,h:f32,slant:f32,tint:Color){
    let tint=fade(tint);
    let scale=((w+slant.abs())/tex.width()).max(h/tex.height());
    let u=1./(scale*tex.width());
    let v=1./(scale*tex.height());
    let vert=|dx:f32,dy:f32|Vertex::new(x+dx,y+dy,0.,0.5+(dx-w*0.5)*u,0.5+(dy-h*0.5)*v,tint);
    let s=slant*0.5;
    draw_mesh(&Mesh {vertices:vec![vert(s,0.),vert(w+s,0.),vert(w-s,h),vert(-s,h)],indices:vec![0,1,2,0,2,3],texture:Some(tex)});
}
pub fn icon(name:&str,x:f32,y:f32,size:f32,tint:Color) {
    let tint=fade(tint);
    let t=texture(name);
    let d=t.size()*(size/t.width().max(t.height()));
    draw_texture_ex(&t,x-d.x/2.,y-d.y/2.,tint,DrawTextureParams{dest_size:Some(d),..Default::default()});
}
pub fn bg(name:&str,dim:f32){
    let b=bounds();
    image(name,b.x,b.y,b.w,b.h,WHITE);
    draw_rectangle(b.x,b.y,b.w,b.h,a(BLACK,dim));
}
/// Full logical-canvas helpers for backgrounds and overlays. They follow the
/// adaptive canvas at any window aspect ratio, unlike the 1600x900 design rect.
pub fn full_rect(c:Color){let b=bounds();draw_rectangle(b.x,b.y,b.w,b.h,c);}
pub fn full_image(name:&str,tint:Color){let b=bounds();image(name,b.x,b.y,b.w,b.h,tint);}
pub fn full_cover(name:&str,tint:Color){let b=bounds();cover(name,b.x,b.y,b.w,b.h,0.,tint);}
pub fn full_gradient(top:Color,bottom:Color){let b=bounds();gradient(b.x,b.y,b.w,b.h,0.,top,bottom);}
pub fn top_gradient(height:f32,top:Color,bottom:Color){let b=bounds();gradient(b.x,b.y,b.w,height,0.,top,bottom);}
pub fn bottom_gradient(height:f32,top:Color,bottom:Color){let b=bounds();gradient(b.x,b.bottom()-height,b.w,height,0.,top,bottom);}
pub fn button(s:&str,x:f32,y:f32,w:f32,h:f32,active:bool)->bool {
    let area=Plate::new(x,y,w,h);
    let light=active||area.hover();
    let fill=if light {a(WHITE,0.96)} else {a(INK,0.79)};
    area.fill(fill);
    middle(s,x+w*0.5,y+h*0.5,26.,w-16.,if light {INK}else{WHITE});
    area.clicked()
}
pub fn corner(name:&str,left:bool)->bool{
    let b=bounds();
    let s=1.+if layout()==Layout::Top{0.115}else{0.18}*tablet();
    let p=if left{Plate::top(b.x-30.*s,b.y+8.33*s,175.83*s,93.33*s)}else{Plate::top(b.x+b.w-120.83*s,b.y+b.h-101.66*s,166.*s,93.33*s)};
    let over=p.hover();
    p.fill(a(BLACK,if over{0.84}else{0.97}));
    p.col(if left{p.w-9.}else{0.},9.).fill(WHITE);
    icon(name,if left{b.x+58.33*s}else{b.x+b.w-58.33*s},p.cy(),(if name=="收集品icon"{42.}else{36.})*s,WHITE);
    p.clicked()
}
/// Label baseline pointing up the long edge, 15 degrees right of vertical.
pub fn chapter_caption(s:&str,x:f32,y:f32,size:f32,max_width:f32,c:Color){
    CACHE.with_borrow_mut(|cache|cache.fonts.draw(s,vec2(x,y),size,max_width,0.,0,fade(c),(-75f32).to_radians()));
}
pub fn vertical_center(s:&str,cx:f32,cy:f32,size:f32,max_h:f32,c:Color){
    CACHE.with_borrow_mut(|cache|cache.fonts.draw(s,vec2(cx,cy),size,max_h,0.5,1,fade(c),-std::f32::consts::FRAC_PI_2));
}
pub fn back()->bool{corner("back",true)||escape()}
/// Clip drawing to horizontal scan lines in the logical canvas. A viewport
/// may be letterboxed and the clip must follow it when the window resizes.
pub fn clip_rows(y:f32,bottom:f32,f:impl FnOnce()){
    let b=bounds();
    clip_rect(Rect::new(b.x,y,b.w,bottom-y),f)
}
pub fn clip_rect(r:Rect,f:impl FnOnce()){
    let b=bounds();
    let k=PANEL_ZOOM.get();
    let c=b.center();
    let r=Rect::new(c.x+(r.x-c.x)*k,c.y+(r.y-c.y)*k,r.w*k,r.h*k);
    let Some(r)=r.intersect(b) else{return;};
    let (vx,vy,vw,vh)=camera().viewport.unwrap();
    let top=screen_height() as i32-vh-vy;
    let sx=|v:f32|vx+(vw as f32*(v-b.x)/b.w).round() as i32;
    let sy=|v:f32|top+(vh as f32*(v-b.y)/b.h).round() as i32;
    let rect=(sx(r.x),sy(r.y),sx(r.x+r.w)-sx(r.x),sy(r.y+r.h)-sy(r.y));
    if rect.2<=0||rect.3<=0{return;}
    // No raw context pointer escapes the immediate draw-state calls.
    unsafe{get_internal_gl().quad_gl.scissor(Some(rect));}
    f();
    unsafe{get_internal_gl().quad_gl.scissor(None);}
}

/// Keep the viewport on the GPU through transitions, including letterboxing.
pub struct Snapshot { target:RenderTarget, crop:Rect }

pub fn grab_viewport()->Option<Snapshot>{
    let (sw,sh)=(screen_width(),screen_height());
    // The outgoing game already painted its margins. Preserve the entire
    // window when the wipe switches back to the normal menu camera.
    let (x,y,w,h)=if layout()==Layout::Play{(0,0,sw as i32,sh as i32)}else{camera().viewport?};
    if sw<1.||sh<1.||w<=0||h<=0{return None;}
    // The capture must see the geometry queued before the click.
    unsafe{get_internal_gl().flush();}
    // Miniquad deletes the colour texture together with the render pass.
    // Keep the whole target alive while the snapshot is still on screen;
    // dropping only the pass leaves a stale GL name whose later reuse and
    // second delete would erase unrelated textures (Tap skin, glyph pages).
    let target=render_target(sw as u32,sh as u32);
    target.texture.grab_screen();
    target.texture.set_filter(FilterMode::Linear);
    Some(Snapshot{target,crop:Rect::new(x as f32/sw,y as f32/sh,w as f32/sw,h as f32/sh)})
}

impl Snapshot{
    /// Clip the right-hand remainder to x >= boundary - tan(15°)*(y-450).
    /// The last triangle must remain until its bottom corner leaves the view.
    pub fn draw(&self,boundary:f32,alpha:f32){
        let b=bounds();
        let right=b.x+b.w;
        let start=b.y.max(450.+(boundary-right)/LEAN);
        if start>=b.y+b.h || alpha<=0.{return;}
        let left=|y:f32|(boundary-LEAN*(y-450.)).min(right);
        let v=|x:f32,y:f32|Vertex::new(x,y,0.,
            self.crop.x+self.crop.w*(x-b.x)/b.w,
            self.crop.y+self.crop.h*(1.-(y-b.y)/b.h),a(WHITE,alpha));
        let end=b.y+b.h;
        crate::skin::blend::frame(||{
            draw_mesh(&Mesh{vertices:vec![v(left(start),start),v(right,start),v(right,end),v(left(end),end)],
                indices:vec![0,1,2,0,2,3],texture:Some(self.target.texture.clone())});
        });
    }
}
/// A soft, darkened menu backdrop with the shared TriGrid material.
pub fn menu_bg(name:&str,dim:f32,time:f32,opacity:f32){
    bg(&format!("~{name}"),dim);
    TriGrid::Menu.draw(time,opacity);
}
pub fn grid(t:f32,alpha:f32) {
    TriGrid::Menu.draw(t,(alpha/0.09).min(1.));
}
pub fn arrow(x:f32,y:f32,dir:f32,c:Color){
    for k in [-1.,1.] { draw_line(x-dir*9.,y+k*17.,x+dir*7.,y,4.,c); }
}
pub fn diff_color(d:&str)->Color {match d {"EZ"=>color_u8!(12,181,45,255),"HD"=>color_u8!(0,117,186,255),"IN"=>color_u8!(209,17,15,255),"AT"=>color_u8!(54,54,54,255),"SP"=>color_u8!(129,69,173,255),"Legacy"|"LY"=>color_u8!(173,111,48,255),_=>SUN}}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn adaptive_canvas_fills_any_window_aspect_without_stretching(){
        for (sw,sh) in [(1280.,720.),(1280.,800.),(1024.,768.),(1680.,720.),(2560.,1080.),(720.,1048.),(800.,800.),(3840.,2160.)]{
            let b=fill_bounds_for(sw,sh);
            assert!((b.w/b.h-sw/sh).abs()<1e-4,"{sw}x{sh}: {:?}",b);
            // The 1600x900 design area stays inside and centered.
            assert!(b.x<=0.0001&&b.right()>=W-0.0001&&b.y<=0.0001&&b.bottom()>=H-0.0001,"{sw}x{sh}: {:?}",b);
            assert!((b.center()-vec2(800.,450.)).length()<0.001,"{sw}x{sh}: {:?}",b);
        }
    }
    #[test]
    fn chart_playfield_uses_extra_height_only_on_tall_windows(){
        let tall=fill_bounds_for(1024.,768.);
        assert_eq!(chart_scale_for(tall),vec2(1.,4./3.));
        let wide=fill_bounds_for(2560.,1080.);
        assert_eq!(chart_scale_for(wide),vec2(1.,1.));
        let standard=fill_bounds_for(1280.,720.);
        assert_eq!(chart_scale_for(standard),vec2(1.,1.));
    }
    #[test]
    fn phira_chart_aspect_follows_min_and_force_rules(){
        let wide=fill_bounds_for(1280.,720.);
        // A 4:3 chart on a 16:9 device keeps 4:3 horizontally centred.
        let narrow=chart_scale_for_aspect(wide,4./3.,false);
        assert!((narrow.x-0.75).abs()<1e-5 && (narrow.y-1.).abs()<1e-5,"{narrow:?}");
        let tall=fill_bounds_for(1024.,768.);
        // A 16:9 chart on a 4:3 device stretches to fill the taller screen.
        let stretched=chart_scale_for_aspect(tall,16./9.,false);
        assert!((stretched.x-1.).abs()<1e-5 && (stretched.y-4./3.).abs()<1e-5,"{stretched:?}");
        // forceAspectRatio keeps 16:9 even inside the tall device.
        let forced=chart_scale_for_aspect(tall,16./9.,true);
        assert!((forced.x-1.).abs()<1e-5 && (forced.y-1.).abs()<1e-5,"{forced:?}");
    }
}
