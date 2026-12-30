use super::{Effect, Grade, HitStyle, Kind, Note, Play, Pose, State, Line};
use macroquad::prelude::*;
use std::cell::OnceCell;
use std::f32::consts::PI;

const GOLD: Color = Color::new(1., 0.92, 0.68, 1.);
const BLUE: Color = Color::new(0.64, 0.88, 1., 1.);
const SCROLL: f32 = 900. * 0.6;
const PHIRA_SCALE:f32=1600.*0.13175016/(989.*0.18);

fn transformed(pivot:Vec2,position:Vec2,angle:f32,scale:Vec2,draw:impl FnOnce()){
    let matrix=Mat4::from_translation(position.extend(0.)) * Mat4::from_rotation_z(angle)
        * Mat4::from_scale(scale.extend(1.)) * Mat4::from_translation((-pivot).extend(0.));
    // The renderer calls these on the graphics thread. Do not retain a
    // reference to the GL context across draw(), which can itself call GL.
    unsafe { get_internal_gl().quad_gl.push_model_matrix(matrix); }
    draw();
    unsafe { get_internal_gl().quad_gl.pop_model_matrix(); }
}

struct Skin {
    tap: [Texture2D; 2],
    drag: [Texture2D; 2],
    flick: [Texture2D; 2],
    head: [Texture2D; 2],
    body: [Texture2D; 2],
    tail: Texture2D,
}

thread_local! {
    static SKIN: OnceCell<Skin> = const { OnceCell::new() };
}

pub(super) fn texture(name: &str) -> Option<Texture2D> {
    let data = std::fs::read(format!("assets/ui/{name}.png")).ok()?;
    let mut image = Image::from_file_with_format(&data, None).ok()?;
    crate::skin::blend::prepare_rgba(&mut image.bytes);
    Some(Texture2D::from_image(&image))
}

impl Skin {
    fn load() -> Self {
        // A replacement skin can be incomplete during development. Keep each
        // note playable with a colored fallback if a sprite is unavailable.
        let block = |name, color| {
            texture(name).unwrap_or_else(|| {
                let mut pixel=Image::gen_image_color(1, 1, color);
                crate::skin::blend::prepare_rgba(&mut pixel.bytes);
                Texture2D::from_image(&pixel)
            })
        };
        let pair = |a, b, color| [block(a, color), block(b, color)];
        Self {
            tap: pair("Tap2", "Tap2HL", SKYBLUE),
            drag: pair("Drag (1)", "DragHL", YELLOW),
            flick: pair("Flick2", "Flick2HL", PINK),
            body: pair("Hold", "Hold2HL_1", BLUE.with_alpha(0.6)),
            head: pair("Hold_Head", "Hold2HL_0", BLUE),
            tail: block("Hold_End", WHITE),
        }
    }
}

pub(super) fn sprite(texture: &Texture2D, center: Vec2, size: Vec2, angle: f32, color: Color) {
    let corner = center - size * 0.5;
    draw_texture_ex(texture, corner.x, corner.y, color, DrawTextureParams {
        dest_size: Some(size),
        rotation: angle,
        ..Default::default()
    });
}

impl Play {
    /// An attached RPE line controls one existing HUD widget. Its origin is
    /// an offset from the widget's anchor rather than a playfield coordinate.
    pub fn hud(&self,time:f32,key:&str,pivot:Vec2,draw:impl FnOnce(Color)){
        let Some(index)=self.lines.iter().rposition(|l|l.ui.as_deref()==Some(key)) else{
            draw(WHITE);return;
        };
        let now=time-self.offset;
        let pose=self.poses(now)[index];
        if pose.alpha<=0.{return;}
        let visuals=&self.lines[index].visuals;
        let color=visuals.color(now,WHITE).with_alpha(pose.alpha);
        transformed(pivot,pivot+pose.origin-vec2(800.,450.),pose.angle,visuals.scale(now),||draw(color));
    }

    /// Optional, called on the graphics thread during loading.
    pub fn preload() {
        SKIN.with(|s| { s.get_or_init(Skin::load); });
    }

    pub fn skin_preview(custom:Option<&crate::skin::Skin>,style:HitStyle,age:f32){
        let y=575.;
        let width=105.;
        let pos=|i|vec2(838.+i as f32*134.,y);
        if let Some(pack)=custom{
            crate::skin::blend::draw(||{
            for (i,tex) in [&pack.notes[0][0],&pack.notes[1][1],&pack.notes[0][2]].into_iter().enumerate(){
                let height=width*tex.height()/tex.width();
                sprite(tex,pos(i),vec2(width,height).min(vec2(width,58.)),0.,WHITE);
            }
            draw_custom_hold(pack,1,pos(3),vec2(0.,-1.),34.,width,0.,WHITE,true);
            pack.draw_hit(pos(0),width,age%pack.info.hit_fx_duration,true,0.,72);
            });
        }else{
            crate::skin::blend::draw(||SKIN.with(|s|{
                let skin=s.get_or_init(Skin::load);
                for (i,(tex,h)) in [(&skin.tap[0],11.),(&skin.drag[1],17.),(&skin.flick[0],23.),(&skin.head[1],16.)].into_iter().enumerate(){
                    sprite(tex,pos(i),vec2(width,h),0.,WHITE);
                }
            }));
            style.draw(pos(0),width,age%0.5,true,72);
        }
    }

    pub fn draw(&self, time: f32, scale: f32, fx: bool) {
        self.draw_with_effects(time,scale,fx.then_some(HitStyle::default()));
    }

    pub fn draw_with_effects(&self, time: f32, scale: f32, fx: Option<HitStyle>) {
        let now = time - self.offset;
        let scale = scale.clamp(0.35, 2.5)*if self.community{PHIRA_SCALE}else{1.};
        let poses = self.poses(now);
        let chart_height = self.chart_viewport().h;
        crate::skin::with_active(|custom| {
        let color = if !self.fc_indicator || self.stats.miss + self.stats.bad != 0 {
            WHITE
        } else if self.stats.good != 0 {
            BLUE
        } else {
            GOLD
        };
        crate::skin::blend::straight(||{
        for &index in &self.line_order {
            let pose=poses[index];
            if pose.alpha<=0.{continue;}
            let line=&self.lines[index];
            let visuals=&line.visuals;
            let size=visuals.scale(now);
            if size.x.abs()<1e-6 || size.y.abs()<1e-6 {continue;}
            if let Some(text)=visuals.text(now){
                let tint=visuals.color(now,WHITE).with_alpha(pose.alpha);
                if !text.is_empty(){
                    transformed(Vec2::ZERO,pose.origin,pose.angle,size,||{
                        let first_y=-20.*(text.lines().count() as f32-1.);
                        for (i,row) in text.lines().enumerate(){
                            crate::ui::rotated_label(row,vec2(0.,first_y+40.*i as f32),36.,5000.,0.,tint);
                        }
                    });
                }
            }else{
                let (extent,thickness)=line.stroke(self.community,pose.axis,chart_height);
                let a=pose.origin-extent*size.x;
                let b=pose.origin+extent*size.x;
                let width=size.y.abs()*thickness;
                draw_line(a.x,a.y,b.x,b.y,width,visuals.color(now,custom.filter(|_|color!=WHITE).map_or(color,|s|s.fx_color(self.stats.good==0)).with_alpha(1.)).with_alpha(pose.alpha));
            }
        }
        });
        SKIN.with(|s| {
            let skin = s.get_or_init(Skin::load);
            let render=||{
            let order:&[&[Kind]]=if self.community{
                &[&[Kind::Hold],&[Kind::Drag],&[Kind::Tap],&[Kind::Flick]]
            }else{
                &[&[Kind::Hold],&[Kind::Drag,Kind::Tap,Kind::Flick]]
            };
            for group in order {
                for n in self.decorations.iter().rev().chain(self.notes.iter().rev()) {
                    if !group.contains(&n.kind)||matches!(n.state,State::Done)||n.time-now>n.lead {
                        continue;
                    }
                    let mut pose=poses[n.line];
                    let line=&self.lines[n.line];
                    if pose.hidden||line.ui.is_some()||n.time>pose.visible_until {continue;}
                    if n.kind==Kind::Hold{
                        if now>=n.end{continue;}
                    }else if n.decorative{
                        if pose.cover && now>=n.time{continue;}
                    }else if now>=n.time+0.16 || (!pose.cover && matches!(n.state,State::Missed)){continue;}
                    if !self.community{pose.scroll=SCROLL;}
                    let highlight=if self.community{n.community_highlight}else{n.highlight};
                    n.render(line,pose, now, scale, skin, self.highlight && highlight,custom);
                }
            }
            if let Some(style)=fx {
                for effect in &self.effects {
                    effect.render(now, scale, skin,style,custom);
                }
            }
            };
            crate::skin::blend::draw(render);
        });
        });
    }
}

impl Note {
    /// Current screen-space position of the note head at `now`. This mirrors
    /// `render` and is used so a Bad effect appears where the note was hit,
    /// rather than on the judgement line.
    pub(super) fn visual_position(&self, line:&Line, mut pose: Pose, now: f32, community: bool) -> Vec2 {
        if !community { pose.scroll = SCROLL; }
        let hold = self.kind == Kind::Hold;
        let delta = (self.floor - pose.floor) as f32;
        let height = delta * pose.scroll
            + if self.speed != 0. { self.y_offset / self.speed } else { 0. };
        let (x, y, _size, _opacity, incline) = line.visuals.note(height, now);
        let scroll = pose.scroll * y;
        let distance = if hold && self.tail_floor.is_none() {
            if now > self.time { 0. } else { delta * scroll }
        } else if hold && now > self.time {
            0.
        } else {
            delta * self.speed * scroll
        };
        let axis = pose.normal * if self.above { 1. } else { -1. };
        let horizontal = if hold {
            self.x
        } else {
            self.x * x * (1. - incline * (distance + self.y_offset) / 360.)
        };
        pose.target(horizontal) + axis * (distance + self.y_offset)
    }

    fn render(&self, line:&Line,pose: Pose, now: f32, scale: f32, skin: &Skin,highlight:bool,custom:Option<&crate::skin::Skin>) {
        let hold = self.kind == Kind::Hold;
        let delta = (self.floor - pose.floor) as f32;
        let height=delta*pose.scroll+if self.speed!=0.{self.y_offset/self.speed}else{0.};
        let (x,y,size,opacity,incline)=line.visuals.note(height,now);
        let width_scale=self.width*size;
        let opacity=(opacity*self.opacity).clamp(0.,1.);
        if opacity<=0.||width_scale==0.{return;}
        let scroll=pose.scroll*y;
        let distance = if hold && self.tail_floor.is_none() {
            if now > self.time { 0. } else { delta * scroll }
        } else if hold && now>self.time {
            0.
        } else {
            delta * self.speed * scroll
        };
        let covered=if line.native(){distance < -0.01 || self.speed==0.}else{distance<= -0.8};
        if pose.cover && now < self.time && covered {
            return;
        }
        let axis = pose.normal * if self.above { 1. } else { -1. };
        let horizontal=if hold{self.x}else{self.x*x*(1.-incline*(distance+self.y_offset)/360.)};
        let head = pose.target(horizontal) + axis * (distance+self.y_offset);
        let length = if let Some(end)=self.tail_floor{
            let head_floor=if now>self.time{pose.floor}else{self.floor};
            (end-head_floor) as f32*self.speed*scroll
        }else if hold {
            (self.end - now.max(self.time)).max(0.) * self.speed * scroll
        } else {
            0.
        };
        let tail = head + axis * length;
        let margin = 120. * scale*width_scale.abs().max(1.);
        let canvas=crate::ui::bounds();
        if head.x.max(tail.x) < canvas.x-margin || head.x.min(tail.x) > canvas.right()+margin
            || head.y.max(tail.y) < canvas.y-margin || head.y.min(tail.y) > canvas.bottom()+margin {
            return;
        }
        let angle = pose.angle + if self.above { 0. } else { PI };
        let unit = 0.18 * scale;
        let hl = highlight as usize;
        if let Some(pack)=custom {
            let width=989.*unit*width_scale;
            let alpha=if hold && matches!(self.state,State::Missed){0.38}else if !hold&&pose.cover{(1.-(now-self.time).max(0.)/0.16).max(0.)}else{1.};
            let tint=self.tint.with_alpha(alpha*opacity);
            if hold {
                draw_custom_hold(pack,hl,head,axis,length.max(0.),width,angle,tint,!matches!(self.state,State::Holding{..}));
            } else {
                let i=match self.kind{Kind::Tap=>0,Kind::Drag=>1,Kind::Flick=>2,Kind::Hold=>unreachable!()};
                let tex=&pack.notes[hl][i];
                sprite(tex,head,vec2(width,width.abs()*tex.height()/tex.width()),angle,tint);
            }
            return;
        }
        if hold {
            let alpha = if matches!(self.state, State::Missed) { 0.38 } else { 1. };
            let tint = self.tint.with_alpha(alpha*opacity);
            let width = if highlight { 1060. } else { 989. } * unit*width_scale;
            let body_angle = axis.y.atan2(axis.x) + std::f32::consts::FRAC_PI_2;
            sprite(&skin.body[hl], (head + tail) * 0.5, vec2(width, length * axis.length()), body_angle, tint);
            sprite(&skin.tail, tail, vec2(989.*width_scale, 50.) * unit, angle, tint);
            if !matches!(self.state, State::Holding {..}) {
                let size = vec2(width, if highlight { 97. } else { 50. } * unit);
                sprite(&skin.head[hl], head, size, angle, tint);
            }
        } else {
            let (tex, height) = match self.kind {
                Kind::Tap => (&skin.tap[hl], 100.),
                Kind::Drag => (&skin.drag[hl], 60.),
                Kind::Flick => (&skin.flick[hl], 200.),
                Kind::Hold => unreachable!(),
            };
            let border = if highlight { 100. } else { 0. };
            let size = vec2((989. + border)*width_scale, height + border) * unit;
            let alpha = if pose.cover{(1. - (now - self.time).max(0.) / 0.16).max(0.)}else{1.};
            sprite(tex, head, size, angle, self.tint.with_alpha(alpha*opacity));
        }
    }
}

impl Effect {
    fn render(&self, now: f32, scale: f32, skin: &Skin,style:HitStyle,custom:Option<&crate::skin::Skin>) {
        let elapsed = now - self.time;
        if elapsed < 0. {
            return;
        }
        if self.grade == Grade::Bad {
            let t = elapsed / 0.5;
            if t >= 1. {
                return;
            }
            let tex=custom.map_or(&skin.tap[0],|s|&s.notes[0][0]);
            let height=if custom.is_some(){178.*tex.height()/tex.width()}else{18.};
            sprite(tex, self.position, vec2(178.,height) * scale, self.angle,
                Color::new(0.66, 0.24, 0.26, 1. - t));
            return;
        }
        let seed=self.time.to_bits() ^ self.position.x.to_bits().rotate_left(13)
            ^ self.position.y.to_bits().rotate_right(7);
        if let Some(pack)=custom{
            pack.draw_hit(self.position,989.*0.18*scale,elapsed,self.grade==Grade::Perfect,self.angle,seed);
        }else{style.draw_prepared(self.position,989.*0.18*scale,elapsed,self.grade==Grade::Perfect,seed);}
    }
}

fn draw_custom_hold(pack:&crate::skin::Skin,hl:usize,head:Vec2,axis:Vec2,len:f32,width:f32,angle:f32,tint:Color,show_head:bool){
    // The pose axis is stretched on tall windows. Sprites are laid out in
    // screen units, so normalize the direction and scale the body length to
    // match the actual head-to-tail distance.
    let axis_len=axis.length().max(1e-6);
    let dir=axis/axis_len;
    let len=len*axis_len;
    let body_angle=dir.y.atan2(dir.x)+std::f32::consts::FRAC_PI_2;
    let [tail,body,cap]=&pack.holds[hl];
    let height=|tex:&Texture2D|width.abs()*tex.height()/tex.width();
    if let Some(tex)=body && len>0. {
        let mut tile=height(tex).max(1.);
        if !pack.info.hold_repeat {tile=len;}
        let count=(len/tile).ceil() as usize;
        if count>128{tile=len/128.;}
        for i in 0..count.min(128){
            let start=i as f32*tile;
            let visible=(len-start).min(tile);
            let center=head+dir*(start+visible*0.5);
            let origin=center-vec2(width,visible)*0.5;
            draw_texture_ex(tex,origin.x,origin.y,tint,DrawTextureParams{
                dest_size:Some(vec2(width,visible)),rotation:body_angle,
                source:Some(Rect::new(0.,tex.height()*(1.-visible/tile),tex.width(),tex.height()*visible/tile)),..Default::default()
            });
        }
    }
    let shift=if pack.info.hold_compact{0.}else{0.5};
    if let Some(tex)=tail {let h=height(tex);sprite(tex,head+dir*(len+shift*h),vec2(width,h),angle,tint);}
    if let Some(tex)=cap && (show_head||pack.info.hold_keep_head){let h=height(tex);sprite(tex,head-dir*(shift*h),vec2(width,h),angle,tint);}
}
