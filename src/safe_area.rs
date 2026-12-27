//! The editor uses the same physical rectangle as play and commits only on Apply.
use super::*;
use ui::play_area::{Aspect,Frame,PlayArea,MAX_MARGIN,MIN_SCALE};

const PANEL:Plate=Plate::new(1000.,141.,498.,574.);
const RESET:Plate=Plate::new(903.,746.,210.,77.);
const APPLY:Plate=Plate::new(1130.,746.,271.,77.);

#[derive(Clone,Copy)]
enum Drag {
    Edge { side:usize, start:f32, value:f32 },
    Slider(usize),
}
#[derive(Default)]
pub(super) struct Editor {
    pub(super) draft:PlayArea,
    drag:Option<Drag>,
}

#[derive(Clone,Copy)]
struct Preview {
    screen:Rect,
    device:Rect,
    padded:Rect,
    active:Rect,
    frame:Frame,
}

impl Preview {
    fn new(cfg:PlayArea,size:Vec2,insets:[f32;4])->Self{
        let frame=Frame::new(size,cfg,insets);
        let scale=(784./size.x).min(505./size.y);
        let origin=vec2(454.,422.)-size*scale*0.5;
        let project=|r:Rect|Rect::new(origin.x+r.x*scale,origin.y+r.y*scale,r.w*scale,r.h*scale);
        Self{
            screen:project(Rect::new(0.,0.,size.x,size.y)),
            device:project(cfg.device_rect(size,insets)),
            padded:project(cfg.padded_rect(size,insets)),
            active:project(frame.viewport),
            frame,
        }
    }

    fn edges(self)->[Vec2;4]{
        let r=self.padded;
        let c=r.center();
        [vec2(r.x,c.y),vec2(c.x,r.y),vec2(r.right(),c.y),vec2(c.x,r.bottom())]
    }

    fn side_at(self,p:Vec2)->Option<usize>{
        self.edges().into_iter().enumerate()
            .filter(|(i,v)|{
                let d=(*v-p).abs();
                if i%2==0{d.x<=31. && d.y<=self.padded.h*0.42}
                else{d.y<=31. && d.x<=self.padded.w*0.42}
            })
            .min_by(|(_,a),(_,b)|a.distance_squared(p).total_cmp(&b.distance_squared(p)))
            .map(|(i,_)|i)
    }

    fn paint(self,s:&data::Song,d:usize,profile:&Profile,t:f32,focus:Option<usize>){
        let r=self.screen;
        let v=self.active;
        let c=v.center();
        let b=self.frame.canvas;
        let unit=v.w/b.w;
        let brightness=1.-profile.dim.clamp(0.,1.);
        let backdrop=|k|image(s.backdrop(d),r.x,r.y,r.w,r.h,Color::new(k,k,k,1.));
        let heavy=format!("~{}",s.art(d));
        let margin=|k|image(&heavy,r.x,r.y,r.w,r.h,Color::new(k,k,k,1.));
        draw_rectangle(r.x-6.,r.y-6.,r.w+12.,r.h+12.,a(BLACK,0.64));
        margin(brightness*0.85);
        clip_rect(v,||{
            backdrop(brightness);
            draw_rectangle(v.x,v.y,v.w*0.37,7.*unit,WHITE);
            icon("Pause",v.x+46.*unit,v.y+54.*unit,32.*unit,WHITE);
            right("0372160",v.right()-58.*unit,v.y+62.*unit,54.*unit,WHITE);
            center("128",c.x,v.y+62.*unit,59.*unit,WHITE);
            center("COMBO",c.x,v.y+110.*unit,22.*unit,WHITE);
            fit(&s.title,v.x+48.*unit,v.bottom()-45.*unit,31.*unit,(b.w-660.)*unit,WHITE);
            right(&s.charts[d].name(),v.right()-56.*unit,v.bottom()-45.*unit,30.*unit,WHITE);
            let line=v.y+v.h*0.78;
            draw_line(v.x,line,v.right(),line,v.h*0.0075,if profile.fc_indicator{color_u8!(255,248,169,255)}else{WHITE});
            let w=play::CALIBRATION_NOTE_WIDTH*unit*profile.scale;
            crate::skin::with_active(|skin|{
                for (i,dx) in [-0.23,0.15,-0.04].into_iter().enumerate(){
                    let phase=(t*0.6+i as f32/3.).fract();
                    let x=c.x+dx*v.w;
                    let y=line-v.h*(1.-phase)*0.60;
                    if let Some(skin)=skin{
                        let note=&skin.notes[0][0];
                        let h=w*note.height()/note.width();
                        crate::skin::blend::draw(||draw_texture_ex(note,x-w*0.5,y-h*0.5,WHITE,DrawTextureParams{dest_size:Some(vec2(w,h)),..Default::default()}));
                    }else{
                        icon("Tap2",x,y,w,WHITE);
                    }
                }
            });
        });
        draw_rectangle_lines(r.x,r.y,r.w,r.h,2.,a(WHITE,0.45));
        let p=self.padded;
        draw_rectangle_lines(p.x,p.y,p.w,p.h,2.,a(CYAN_LIGHT,0.76));
        draw_rectangle_lines(v.x,v.y,v.w,v.h,3.5,WHITE);
        for (i,h) in self.edges().into_iter().enumerate(){
            let col=if focus==Some(i){SUN}else{CYAN_LIGHT};
            let delta=if i%2==0{vec2(0.,23.)}else{vec2(23.,0.)};
            let (start,end)=(h-delta,h+delta);
            for (width,color) in [(14.,a(BLACK,0.62)),(9.,col)]{
                draw_line(start.x,start.y,end.x,end.y,width,color);
            }
        }
        let px=self.frame.viewport;
        let strip=Plate::new(101.,730.,706.,85.);
        strip.fill(a(BLACK,0.52));
        label("游玩区域",strip.x+28.,strip.cy(),23.,a(WHITE,0.76));
        right(&format!("{:.0} × {:.0}",px.w,px.h),strip.x+348.,strip.cy(),28.,WHITE);
        strip.col(378.,2.).row(753.,39.).fill(a(WHITE,0.33));
        middle("拖动蓝色边框调整留白",strip.x+537.,strip.cy(),22.,264.,CYAN_LIGHT);
    }
}

fn slider_row(i:usize)->Plate {
    let y=353.+i as f32*73.;
    PANEL.row(y-32.,64.).col(26.,PANEL.w-52.)
}
fn track(i:usize)->Plate {
    let row=slider_row(i);
    row.row(row.cy()-3.,6.).col(106.,row.w-210.)
}

fn limits(i:usize)->(f32,f32){
    if i==0{(MIN_SCALE,100.)}else{(0.,MAX_MARGIN)}
}
fn half_step(value:f32)->f32{(value*2.).round()*0.5}

impl Editor {
    fn value(&mut self,i:usize)->&mut f32{
        if i==0{&mut self.draft.scale}else{&mut self.draft.margins[i-1]}
    }

    fn interact(&mut self,preview:Preview){
        if pressed(){
            let p=pointer_start();
            self.drag=if let Some(side)=preview.side_at(p){
                Some(Drag::Edge{side,start:p[side%2],value:self.draft.margins[side]})
            }else{
                (0..5).find(|&i|{
                    let r=slider_row(i);
                    r.col(84.,r.w-168.).contains(p)
                }).map(Drag::Slider)
            };
        }
        if down()||released(){
            let p=mouse();
            match self.drag{
                Some(Drag::Edge{side,start,value})=>{
                    let span=if side%2==0{preview.device.w}else{preview.device.h};
                    let delta=(p[side%2]-start)*if side<2{100.}else{-100.};
                    self.draft.margins[side]=half_step(value+delta/span).clamp(0.,MAX_MARGIN);
                }
                Some(Drag::Slider(i))=>{
                    let r=track(i);
                    let (min,max)=limits(i);
                    *self.value(i)=half_step(min+(max-min)*((p.x-r.x)/r.w).clamp(0.,1.));
                }
                None=>{}
            }
        }
        if released()||!down(){self.drag=None;}
    }

    fn controls(&mut self)->bool{
        PANEL.shadow(14.,0.32);
        PANEL.fill(a(BLACK,0.68));
        let mut changed=false;
        let sys=PANEL.row(156.,54.).col(26.,PANEL.w-52.);
        label("跟随系统安全区",sys.x,sys.cy(),24.,WHITE);
        let toggle=sys.col(sys.w-111.,111.);
        if sys.clicked(){
            self.draft.system=!self.draft.system;
            changed=true;
        }
        let enabled=self.draft.system;
        toggle.fill(if enabled{WHITE}else{a(WHITE,0.16)});
        toggle.caption(if enabled{"开启"}else{"关闭"},23.,if enabled{INK}else{WHITE});
        let row=PANEL.row(239.,57.).col(26.,PANEL.w-52.);
        let width=(row.w-3.*8.)/4.;
        for (j,ratio) in Aspect::ALL.into_iter().enumerate(){
            let part=row.col((width+8.)*j as f32,width);
            if part.clicked() && self.draft.aspect!=ratio {
                self.draft.aspect=ratio;
                changed=true;
            }
            let selected=self.draft.aspect==ratio;
            part.fill(if selected{WHITE}else{a(WHITE,if part.hover(){0.26}else{0.13})});
            part.caption(ratio.label(),22.,if selected{INK}else{WHITE});
        }
        for (i,title) in ["整体缩放","左侧","顶部","右侧","底部"].into_iter().enumerate(){
            let active=match self.drag{
                Some(Drag::Edge{side,..})=>side+1==i,
                Some(Drag::Slider(j))=>i==j,
                _=>false,
            };
            let row=slider_row(i);
            let r=track(i);
            let value=*self.value(i);
            let (min,max)=limits(i);
            let color=if active{SUN}else{CYAN_LIGHT};
            let amount=r.w*(value-min)/(max-min);
            label(title,row.x,row.cy(),22.,WHITE);
            right(&format!("{value:.1}%"),row.x+row.w,row.cy(),22.,if active{color}else{WHITE});
            r.fill(a(WHITE,0.23));
            if amount>0.{r.col(0.,amount).fill(color);}
            Plate::new(r.x+amount-9.,r.cy()-15.,18.,30.).fill(if active{color}else{WHITE});
        }
        changed
    }
}

impl App {
    pub(super) fn open_safe_area(&mut self){
        self.area=Editor{draft:self.cfg.play_area,..Default::default()};
        self.sound("Tap1");
        self.go(SafeArea);
    }
    pub(super) fn safe_area_screen(&mut self){
        let size=play_area::size();
        let insets=play_area::system();
        let song=&self.db.songs[self.lib.song];
        let diff=self.lib.diff;
        menu_bg(song.backdrop(diff),0.58,self.grid_time(),0.7);
        let header=Plate::top(202.,top()+8.33,410.,93.33);
        header.fill(a(BLACK,0.82));
        label("谱面安全区",header.x+35.,header.cy(),34.,WHITE);
        right(&format!("{:.0} × {:.0}",size.x,size.y),header.x+376.,header.cy(),21.,a(WHITE,0.75));

        let editor=&mut self.area;
        editor.interact(Preview::new(editor.draft,size,insets));
        let changed=editor.controls();
        let view=Preview::new(editor.draft,size,insets);
        let focus=match editor.drag{
            Some(Drag::Edge{side,..})=>Some(side),
            Some(Drag::Slider(i))=>i.checked_sub(1),
            _=>view.side_at(mouse()),
        };
        view.paint(song,diff,&self.cfg,self.page_time,focus);
        RESET.fill(a(BLACK,if RESET.hover(){0.8}else{0.56}));
        RESET.caption("恢复默认",25.,WHITE);
        APPLY.fill(if APPLY.hover(){CYAN_LIGHT}else{WHITE});
        APPLY.caption("应用",28.,INK);
        if changed{self.sound("Tap1");}
        if back(){
            self.sound("Tap2");
            self.go(Settings);
        }else if RESET.clicked(){
            self.area=Editor::default();
            self.sound("Tap2");
        }else if APPLY.clicked()||key(KeyCode::Enter){
            let before=std::mem::replace(&mut self.cfg.play_area,self.area.draft.normalized());
            if let Err(e)=self.try_save(){
                self.cfg.play_area=before;
                self.notice(format!("安全区保存失败。{e}"));
            }else{
                self.sound("Tap1");
                self.go(Settings);
                self.notice("已应用谱面安全区");
            }
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn preview_agrees_with_gameplay_after_fitting(){
        for size in [vec2(1280.,960.),vec2(2340.,1080.),vec2(1600.,900.)]{
            let cfg=PlayArea{aspect:Aspect::Wide,scale:82.,margins:[3.,5.,1.,0.],..Default::default()};
            let view=Preview::new(cfg,size,[0.04,0.,0.,0.03]);
            let k=view.screen.w/size.x;
            assert!((view.active.w-view.frame.viewport.w*k).abs()<0.001);
            assert!(view.active.center().distance(view.screen.point()+view.frame.viewport.center()*k)<0.001);
            for (i,p) in view.edges().into_iter().enumerate(){assert_eq!(view.side_at(p),Some(i));}
            assert_eq!(view.side_at(view.screen.center()),None);
        }
    }
}
