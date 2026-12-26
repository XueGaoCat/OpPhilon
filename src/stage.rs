use super::*;
use library::rank;
use std::sync::mpsc::{self,Receiver};

#[derive(Default)]
pub struct Stage {
    pub current:(usize,usize),
    pub course:Vec<(usize,usize)>,
    pub results:Vec<Stats>,
    pub event:Option<u8>,
    pub tutorial:bool,
    pub auto:bool,
    pub play:Option<Play>,
    pub time:f32,
    pub length:f32,
    pub best:Stats,
    pub detail:bool,
    pub buffer:Option<RenderTarget>,
    pub frozen:Option<Texture2D>,
    pub(crate) load:Option<Receiver<Result<Play,String>>>,
    pub(crate) track:String, pub(crate) last_tap:f64,
}
impl Stage{
    pub fn score(&self)->u32 {self.results.iter().map(|s|s.score).sum()}
    pub fn level(&self,db:&Data)->u32 {self.course.iter().map(|&(i,d)|db.songs[i].charts[d].level as u32).sum()}
    fn origin(&self,event_return:Scene)->Scene {
        if self.tutorial {Settings} else if self.event.is_some(){event_return}else{Songs}
    }
    fn course(&self)->bool{self.course.len()==3}
}
impl App{
    pub fn begin_selection(&mut self){
        if self.lib.challenge&&self.lib.picks.len()!=3{return;}
        if !self.lib.challenge && self.rehearsal.is_some(){
            self.event_return=Songs;
            let name=self.db.songs[self.lib.song].id.split('.').next().unwrap_or_default();
            match name{
                "Spasmodic"=>{self.go(Event(14));return;}
                "Igallta"=>{self.go(Event(15));return;}
                "Rrharil"|"ChronosCollapseLaCampanella"=>{self.go(Movie(18));return;}
                _=>{}
            }
        }
        self.stage=Stage{auto:self.lib.auto,..Default::default()};
        if self.lib.challenge{
            self.stage.course=self.lib.picks.clone();
            self.sound("课题组开始游戏音效");
            self.stage.current=self.stage.course[0];
        }else{
            self.stage.current=(self.lib.song,self.lib.diff);
            self.sound("Tap7");self.sound("Quit");
        }
        self.load_chart();
    }
    pub fn tutorial(&mut self){
        if matches!(self.return_to,Results|CourseEnd){self.return_to=Chapters;}
        self.stage=Stage{tutorial:true,current:(self.db.find("Introduction"),0),..Default::default()};
        self.load_chart();
    }
    pub fn play_event(&mut self,index:u8){
        let id=self.db.find(events::event_song(index));
        let rank=&self.db.songs[self.lib.song].charts[self.lib.diff].difficulty;
        let d=self.db.songs[id].diff(rank);
        self.stage=Stage{current:(id,d),event:Some(index),auto:self.lib.auto,..Default::default()};
        self.load_chart();
    }
    fn load_chart(&mut self){
        self.go(if self.stage.course(){CourseStart}else{Ready});
        self.intro_tip=rand::gen_range(0,self.db.tips.len());
        let (i,d)=self.stage.current;
        let s=&self.db.songs[i];
        let mut path=s.charts[d].path.clone();
        let is_phira=s.charts[d].source=="Phira";
        let (offset,speed_170)=(s.charts[d].offset,s.charts[d].speed_170);
        self.stage.track=s.track(d).into();
        if !s.variants.is_empty(){
            let choice=rand::gen_range(0,s.variants.len()+1);
            if let Some(v)=s.variants.get(choice) && let Some(c)=v.charts.get(d){
                path.clone_from(&c.path);self.stage.track.clone_from(&v.audio);
            }
        }
        self.stage.best=self.cfg.best(s,d);
        self.stage.detail=false;
        self.stage.play=None;self.stage.time=0.;self.stage.last_tap=-1.;
        let (tx,rx)=mpsc::channel();
        self.stage.load=Some(rx);
        let mirror=self.cfg.mirror && !self.stage.tutorial && !self.stage.course();
        std::thread::spawn(move||{
            let result=Play::load_file(&path,offset,speed_170).map(|mut play|{play.set_community(is_phira);play.set_mirror(mirror);play});
            let _=tx.send(result);
        });
    }
    fn leave_stage(&mut self){
        let to=self.stage.origin(self.event_return);
        self.stage=Stage::default();
        if to==Songs {
            self.lib.sort(&self.db,&self.cfg);
            let image=self.db.chapters[self.lib.chapter].image.as_str();
            if self.story_tools && image=="MainStory8_2" { self.caps.ch8_detail=false; self.go(Ch8); return; }
            if self.story_tools && image=="MainStory9" { self.enter_ch9(self.caps.ch9_phase); return; }
        }
        self.load_page(to);
    }
    fn retry(&mut self){
        self.stage.results.clear();
        if self.stage.course(){ self.stage.current=self.stage.course[0]; }
        self.load_chart();
    }
    pub fn ready(&mut self){
        let t=self.page_time;
        let (id,d)=self.stage.current;
        let s=&self.db.songs[id];
        let c=&s.charts[d];
        // Chart-introduction page. A diagonal wipe from the song list reveals
        // it; afterwards the backdrop brightens out of the darkened state and
        // the tip and info credits arrive on their own clocks. All curves are
        // fitted to the device "start" recording.
        let k=ease((t-0.08)*2.4);
        // Keep the selected row, level and artwork anchored during the hand-off.
        let x=if self.stage.course(){-830.*(1.-k)}else{0.};
        let dim=0.433+0.33*(-(t-0.645).max(0.)/0.692).exp();
        bg(&format!("~{}",s.backdrop(d)),dim);
        let cb=bounds();
        gradient(cb.x,bottom()-250.,cb.w,250.,0.,a(BLACK,0.),a(BLACK,0.56));
        let dx=exit_offset(t);
        library::draw_art(library::cover_panel().offset(dx,0.),s.art(d),self.cfg.mirror&&!self.stage.course()&&!self.stage.tutorial);
        library::draw_selection(s,d,vec2(x+dx,0.));
        if self.stage.course(){
            quad(x+dx-30.,top()+42.,470.,60.,18.,a(INK,0.92));
            label(&format!("课 题 模 式     0{}  /  03",self.stage.results.len()+1),x+dx+40.,top()+71.,24.,WHITE);
            for (j,&(si,di)) in self.stage.course.iter().enumerate(){
                let px=1018.+dx+j as f32*150.;
                cover(self.db.songs[si].art(di),px,top()+43.,142.,72.,20.,if j==self.stage.results.len(){WHITE}else{GRAY});
            }
        }
        if self.cfg.show_info {
            for (caption,value,left,y,delay) in [
                ("Chart",c.charter.as_str(),205.,469.,0.69),
                ("Illustration",s.illustrator.as_str(),182.,540.,0.945)
            ]{
                let alpha=smooth(t-delay);
                let x=left-82.*(1.-ease(t-delay))+dx;
                label(caption,x,y,18.,a(WHITE,0.8*alpha));
                fit(value,x,y+26.,26.,467.,a(WHITE,alpha));
            }
        }
        let tip=smooth((t-0.75)/1.95);
        if tip>0. { fit(&format!("Tip: {}",self.db.tips[self.intro_tip]),cb.x+84.+dx,bottom()-64.,25.,(cb.w-168.).clamp(400.,1135.),a(WHITE,tip)); }
        loading_tag(t,1.05,tip,dx);
        if let Some(tex)=self.wipe.as_ref(){
            tex.draw(wipe_boundary(t),1.);
            if t>=0.55 {self.wipe=None;}
        }
        if t>4.43{
            draw_rectangle(cb.x,cb.y,cb.w,cb.h,a(BLACK,smooth((t-4.43)/0.37)));
        }
        if escape(){ self.leave_stage();return; }
        if let Some(rx)=&self.stage.load {
            let result=match rx.try_recv(){
                Ok(r)=>Some(r),Err(mpsc::TryRecvError::Disconnected)=>Some(Err("谱面读取线程已停止".into())),
                _=>None,
            };
            if let Some(loaded)=result {
                self.stage.load=None;
                match loaded {
                    Ok(play)=>{self.stage.play=Some(play); Play::preload(); if self.cfg.fx{self.cfg.hit_style.preload();}}
                    Err(e)=>{self.leave_stage();self.notice(e);return;}
                }
            }
        }
        if let Some(play)=&self.stage.play && (t>=4.8||(t>0.35&&hit())) {
            let duration=play.end_time();
            let length=match self.audio.start_game(&self.stage.track,play.has_noise()){
                Ok(v)=>v,
                Err(e)=>{self.notice(e);duration}
            };
            self.stage.length=length.max(duration+self.cfg.offset*0.001);
            self.go(Game);
        }
    }
    fn complete(&mut self,stats:Stats){
        let (id,d)=self.stage.current;
        self.stage.results.push(stats);
        if self.stage.course(){
            let n=self.stage.results.len();
            if n<3 {self.stage.current=self.stage.course[n];self.load_chart();return;}
            if !self.stage.auto && self.stage.score()>=2_100_000 &&
                self.stage.level(&self.db)>=self.cfg.challenge_level {
                self.cfg.challenge_level=self.stage.level(&self.db);self.cfg.challenge=self.stage.score();self.save();
            }
            self.go(CourseEnd);
        }else{
            if self.stage.event==Some(16){self.go(Event(17));return;}
            if self.stage.event==Some(17){self.go(Event(19));return;}
            if !self.stage.auto && !self.stage.tutorial && self.stage.event.is_none(){
                self.cfg.record(&self.db.songs[id],d,stats);
                self.rks=self.cfg.rks(&self.db.songs); self.save();
            }
            self.go(Results);
        }
    }

    pub fn game(&mut self){
        let (id,d)=self.stage.current;
        let s=&self.db.songs[id];
        let playing=self.scene==Game;
        if playing&&!self.gallery{
            // Track the decoder but interpolate its discrete buffer updates between frames.
            let old=self.stage.time;
            let estimate=old+(get_frame_time().min(self.page_time)).max(0.);
            self.stage.time=if let Some(audio)=self.audio.pos(){
                let error=audio-estimate;
                if error.abs()>0.09 {audio} else {estimate+error*0.20}
            }else{estimate}.max(old);
        }
        let time=self.stage.time-self.cfg.offset/1000.;
        let Some(play)=self.stage.play.as_mut() else {self.leave_stage();return;};
        if playing{
            let sounds=play.update(time,self.stage.auto);
            self.audio.muffle(play.noise_contact());
            if self.cfg.hit_enabled {
                for i in sounds { self.audio.skin_fx(i as usize,self.cfg.hits,Some(["HitSong0","HitSong1","HitSong2"][i as usize])); }
            }
        }
        let mut output=camera();
        let b=bounds();
        if self.cfg.low_res {
            let (rw,rh)=if b.w/b.h>=W/H {((450.*b.w/b.h).round() as u32,450)}
                else{(800,(800.*b.h/b.w).round() as u32)};
            let rt=self.stage.buffer.get_or_insert_with(||render_target(rw.max(1),rh.max(1)));
            if rt.texture.width()!=rw.max(1) as f32 || rt.texture.height()!=rh.max(1) as f32{
                *rt=render_target(rw.max(1),rh.max(1));
            }
            rt.texture.set_filter(FilterMode::Linear);
            output.render_target=Some(rt.clone());
            output.viewport=None;
            set_camera(&output);
            clear_background(BLACK);
        }
        bg(s.backdrop(d),self.cfg.dim);
        play.set_visual_options(self.cfg.highlight,self.cfg.fc_indicator);
        play.draw_with_effects(time,self.cfg.scale,self.cfg.fx.then_some(self.cfg.hit_style));
        if self.cfg.low_res && let Some(rt)=self.stage.buffer.as_ref(){
            set_camera(&camera());
            draw_texture_ex(&rt.texture,b.x,b.y,WHITE,DrawTextureParams{dest_size:Some(vec2(b.w,b.h)),..Default::default()});
        }
        let stat=play.stats();
        let progress=(self.stage.time/self.stage.length.max(0.01)).clamp(0.,1.);
        let (left,right_edge,top,bottom,cx)=(b.x,b.right(),b.y,b.bottom(),b.center().x);
        play.hud(time,"bar",vec2(cx,top+3.5),|c|draw_rectangle(left,top,b.w*progress,7.,a(c,0.88)));
        play.hud(time,"pause",vec2(left+46.,top+54.),|c|{
            icon("Pause",left+46.,top+54.,32.,c);
            if get_time()-self.stage.last_tap<0.52 {draw_circle_lines(left+46.,top+54.,36.,3.,c);}
        });
        if stat.combo>=3 || self.stage.auto{
            play.hud(time,"combonumber",vec2(cx,top+62.),|c|center(&stat.combo.to_string(),cx,top+62.,59.,c));
            play.hud(time,"combo",vec2(cx,top+110.),|c|center(if self.stage.auto{"AUTOPLAY"}else{"COMBO"},cx,top+110.,22.,c));
        }
        play.hud(time,"score",vec2(right_edge-58.,top+62.),|c|{
            right(&format!("{:07}",stat.score),right_edge-58.,top+62.,54.,c);
            if self.cfg.show_acc {right(&format!("{:.2}%",stat.accuracy*100.),right_edge-58.,top+108.,25.,c);}
        });
        play.hud(time,"name",vec2(left+48.,bottom-45.),|c|fit(&s.title,left+48.,bottom-45.,31.,(b.w-660.).max(240.),c));
        play.hud(time,"level",vec2(right_edge-56.,bottom-45.),|c|right(&s.charts[d].name(),right_edge-56.,bottom-45.,30.,c));
        if self.stage.course.len()==3{label(&format!("0{} / 03",self.stage.results.len()+1),left+150.,top+69.,25.,WHITE);}
        if self.stage.tutorial{tutorial_text(time);}
        // The noise field is the topmost screen layer: it refracts the chart,
        // effects and HUD already drawn this frame. Pause/countdown controls
        // are added afterwards so they are never captured by it.
        play.draw_noise(&camera());
        play.draw_noise_touches();
        match self.scene{
            Game=>{
                self.stage.frozen=None;
                if self.stage.time>=self.stage.length && time>=play.end_time()-0.2 {self.complete(stat);return;}
                let mut pause=key(KeyCode::Escape)||key(KeyCode::Space)||key(KeyCode::P);
                if pressed()&&hover(left+8.,top+10.,100.,92.) {
                    pause|=get_time()-self.stage.last_tap<0.52;
                    self.stage.last_tap=get_time();
                }
                if pause{self.sound("Tap6");self.go(Pause);}
            }
            Pause=>{
                let tex=self.stage.frozen.get_or_insert_with(freeze_frame);
                // OpenGL reads the window from its lower left corner. The raw
                // pause texture keeps that row order, unlike an exported PNG.
                draw_texture_ex(tex,b.x,b.y,WHITE,DrawTextureParams{dest_size:Some(vec2(b.w,b.h)),flip_y:true,..Default::default()});
                draw_rectangle(b.x,b.y,b.w,b.h,a(BLACK,0.40));
                let mut chosen=0;
                for (i,name) in ["back","retry","Resume"].iter().enumerate(){
                    let x=618.+182.*i as f32;
                    let hot=hover(x-70.,382.,140.,136.);
                    if hot{draw_circle(x,450.,58.,a(WHITE,0.16));}
                    if i==0 {
                        draw_line(x+15.,418.,x-18.,450.,3.,WHITE);
                        draw_line(x-18.,450.,x+15.,482.,3.,WHITE);
                    }else if i==1{
                        draw_arc(x,450.,29.,91.,269.,WHITE);
                        draw_triangle(vec2(x,413.),vec2(x,429.),vec2(x+16.,421.),WHITE);
                    }else{
                        icon(name,x,450.,if hot{71.}else{62.},WHITE);
                    }
                    if clicked(x-70.,382.,140.,136.){chosen=i+1;}
                }
                if chosen==1||key(KeyCode::Backspace){self.sound("Tap2");self.leave_stage();}
                else if chosen==2||key(KeyCode::R){self.sound("Tap4");self.retry();}
                else if chosen==3||escape()||key(KeyCode::Enter)||key(KeyCode::Space){self.sound("Tap1");self.go(Countdown);}
            }
            Countdown=>{
                draw_rectangle(b.x,b.y,b.w,b.h,a(BLACK,0.48));
                let t=self.page_time;
                let cy=b.center().y;
                center(&(3-t.floor() as i32).max(1).to_string(),cx,cy+1.,112.+24.*(1.-t.fract()),a(WHITE,1.-t.fract().powi(4)));
                draw_arc(cx,cy,113.,0.,360.*(1.-t.fract()),WHITE);
                if escape(){self.sound("Tap6");self.go(Pause);}else if t>=3.{self.go(Game);}
            }
            _=>{}
        }
    }
    pub fn results(&mut self){
        let (i,d)=self.stage.current;
        let s=&self.db.songs[i];
        let c=&s.charts[d];
        let stat=self.stage.results.last().copied().unwrap_or_default();
        let t=self.page_time;
        bg(s.backdrop(d),0.43);
        let l=84.-920.*(1.-ease(t*2.));
        let r=913.+930.*(1.-ease((t-0.08)*2.));
        quad(l,198.,730.,524.,141.,a(BLACK,0.28));
        cover(s.art(d),l,187.,730.,524.,141.,WHITE);
        gradient(l-48.,545.,730.,166.,45.,a(BLACK,0.),a(BLACK,0.84));
        fit(&s.title,l-18.,656.,43.,472.,WHITE);
        right(&if c.level>0.{format!("Lv.{}",c.level as u32)}else{"Lv.?".into()},l+616.,635.,25.,WHITE);
        right(&c.difficulty.replace("_Error"," ?"),l+610.,673.,26.,WHITE);
        if self.cfg.mirror{icon("mirror",l+112.,233.,128.,WHITE);}
        quad(r,187.,602.,258.,69.,a(INK,0.88));
        quad(r-52.,476.,603.,102.,27.,a(INK,0.88));
        quad(r-88.,609.,603.,102.,27.,a(INK,0.88));
        let score=(stat.score as f32*ease((t-0.15)/0.78)).round() as u32;
        let prev=self.stage.best;
        num(&format!("{score:07}"),r+42.,300.,80.,WHITE);
        let history=if self.stage.auto {"AUTOPLAY".into()}else if self.stage.event.is_some(){"VISION REPLAY".into()}
           else if self.stage.tutorial {"Introduction".into()}else{format!("Best   {:07}      {:+}", prev.score,stat.score as i32-prev.score as i32)};
        fit(&history,r+35.,392.,24.,377.,a(WHITE,0.86));
        rank(stat,r+469.,308.,165.*ease((t-0.37)*2.6));
        for (dx,val,key) in [(88.,stat.max_combo.to_string(),"Max Combo"),(376.,format!("{:.2}%",stat.accuracy*100.),"Accuracy")]{
            center(&val,r+dx,515.,38.,WHITE);
            center(key,r+dx-6.,556.,21.,a(WHITE,0.77));
        }
        for (j,(k,v)) in [("Perfect",stat.perfect),("Good",stat.good),("Bad",stat.bad),("Miss",stat.miss)].into_iter().enumerate(){
            let x=r-20.+j as f32*110.;
            center(&v.to_string(),x,649.,31.,WHITE);
            center(k,x-6.,688.,20.,a(WHITE,0.78));
        }
        label(&format!("Early   {}",stat.early),r+378.,642.,22.,WHITE);
        label(&format!("Late    {}",stat.late),r+369.,680.,22.,WHITE);
        if t>0.5&&clicked(r+360.,200.,198.,212.) {screenshot("result");self.notice("已保存到 preview/result.png");}
        if corner("retry",true)||key(KeyCode::R){self.sound("Tap2");self.retry();return;}
        if corner("backInResault",false)||escape()||key(KeyCode::Enter){self.sound("Tap1");self.leave_stage();return;}
        if button("收 集 品",630.,795.,320.,60.,false){self.go(SaturnBoot);}
        if self.profile(){self.toggle_player_id();}
    }
    pub fn course_end(&mut self){
        let t=self.page_time;
        let score=self.stage.score();
        let level=self.stage.level(&self.db);
        let (kind,tint)=course_rank(score);
        bg("AllSongBlur",0.60);
        if self.stage.detail{
            TriGrid::Menu.draw(self.grid_time(),0.67);
            icon(if score>=2_100_000{"ChallengeClearBackground"}else{"ChallengeFailedBackground"},800.,320.,566.,WHITE);
            center(if score>=2_100_000{"Challenge Clear"}else{"Challenge Failed"},800.,320.,44.,WHITE);
            center(&format!("{score:07}"),800.,468.,79.,WHITE);
            center(&format!("{kind}   {level}"),800.,582.,43.,tint);
            if button("返 回",640.,720.,320.,70.,true)||escape()||key(KeyCode::Enter){self.sound("Tap1");self.leave_stage();}
            return;
        }
        center("课 题 模 式",800.,69.,38.,WHITE);
        for (i,(&(id,d),stats)) in self.stage.course.iter().zip(&self.stage.results).enumerate(){
            let s=&self.db.songs[id];
            let y=132.+i as f32*188.;
            let x=241.-i as f32*50.+1600.*(1.-ease((t-0.09*i as f32)*2.4));
            quad(x,y,1225.,162.,43.,a(INK,0.90));
            cover(s.art(d),x,y,573.,162.,43.,WHITE);
            gradient(x,y,573.,162.,43.,a(BLACK,0.),a(BLACK,0.86));
            fit(&s.title,x+26.,y+123.,33.,360.,WHITE);
            right(&s.charts[d].name(),x+530.,y+122.,22.,WHITE);
            rank(*stats,x+660.,y+81.,110.);
            num(&format!("{:07}",stats.score),x+761.,y+48.,43.,WHITE);
            label(&format!("{:.2}%",stats.accuracy*100.),x+1000.,y+49.,30.,WHITE);
            for (j,(k,v)) in [("Perfect",stats.perfect),("Good",stats.good),("Bad",stats.bad),("Miss",stats.miss),("Max Combo",stats.max_combo)].into_iter().enumerate(){
                let xx=x+760.+91.*j as f32;
                center(&v.to_string(),xx,y+101.,25.,WHITE);
                center(k,xx-6.,y+136.,17.,a(WHITE,0.75));
            }
        }
        label(if self.stage.auto{"AUTOPLAY"}else{"Total Score"},365.,784.,25.,WHITE);
        num(&format!("{score:07}"),567.,784.,57.,WHITE);
        center(&format!("{kind}   {level}"),1004.,784.,35.,tint);
        if corner("retry",true)||key(KeyCode::R){self.sound("Tap2");self.retry();return;}
        if corner("backInResault",false)||key(KeyCode::Enter)||escape(){self.sound("Tap1");self.stage.detail=true;}
        if self.profile(){self.toggle_player_id();}
    }
}
// Interpolate measured displacements with a continuous velocity at each
// sample. The two sweeps have different durations and acceleration profiles.
fn measured(samples:&[f32],position:f32)->f32{
    let n=samples.len()-1;
    let v=position.clamp(0.,n as f32);
    let i=(v as usize).min(n-1);
    let t=v-i as f32;
    let slope=|j:usize|match j{
        0=>samples[1]-samples[0],
        k if k==n=>samples[n]-samples[n-1],
        _=>0.5*(samples[j+1]-samples[j-1])
    };
    samples[i]+(samples[i+1]-samples[i])*smooth(t)
        +t*(1.-t)*((1.-t)*slope(i)-t*slope(i+1))
}
fn wipe_boundary(t:f32)->f32{
    // Zero is the first moving frame, excluding the preceding list scroll.
    let values=[-0.104,0.054,0.167,0.263,0.339,0.405,0.465,0.518,0.567,
        0.611,0.652,0.689,0.724,0.757,0.787,0.816,0.842,0.867,0.89,
        0.912,0.933,0.952,0.97,0.987,1.002,1.016,1.03,1.043,1.055,
        1.065,1.075,1.083,1.096,1.104];
    bounds().w*measured(&values,t*60.)
}
fn exit_offset(t:f32)->f32{
    bounds().w*measured(&[0.,0.005,0.013,0.024,0.041,0.061,0.087,0.12,0.159,0.207,
        0.265,0.336,0.423,0.529,0.665,0.935,1.25],(t-4.)*20.)
}
fn freeze_frame()->Texture2D{
    // Capture only this game's viewport, once, when pause is entered.
    let frame=get_screen_data();
    let (x,y,w,h)=camera().viewport.unwrap();
    let buf=::image::RgbaImage::from_raw(frame.width.into(),frame.height.into(),frame.bytes).unwrap();
    let crop=::image::imageops::crop_imm(&buf,x.max(0) as u32,y.max(0) as u32,w as u32,h as u32);
    // Keep the window aspect so the frozen backdrop can fill it without
    // stretching or leaving a 16:9 encoded texture distorted.
    let (rw,rh)=if w>=h{(240,(240.*h as f32/w as f32).round() as u32)}
        else{((240.*w as f32/h as f32).round() as u32,240)};
    let (rw,rh)=(rw.max(1),rh.max(1));
    let reduced=::image::imageops::resize(&*crop,rw,rh,::image::imageops::FilterType::Triangle);
    let rgba=::image::imageops::blur(&reduced,2.);
    let tex=Texture2D::from_rgba8(rw as u16,rh as u16,&rgba);
    tex.set_filter(FilterMode::Linear);
    tex
}
fn course_rank(score:u32)->(&'static str,Color){
    match score{
        3_000_000.. =>("彩",CYAN_LIGHT),
        2_940_000.. =>("金",SUN),
        2_880_000.. =>("红",PINK),
        2_850_000.. =>("蓝",SKYBLUE),
        2_700_000.. =>("绿",LIME),
        2_100_000.. =>("白",WHITE),
        _=>("Failed",LIGHTGRAY),
    }
}
#[allow(dead_code)]
fn clock(t:f32)->String{let secs=t.max(0.) as u32;format!("{:02}:{:02}",secs/60,secs%60)}
fn draw_arc(x:f32,y:f32,r:f32,from:f32,angle:f32,c:Color){
    for i in 0..100 {
        let p=vec2(x,y)+Vec2::from_angle((from-90.+angle*i as f32/100.).to_radians())*r;
        let q=vec2(x,y)+Vec2::from_angle((from-90.+angle*(i+1) as f32/100.).to_radians())*r;
        draw_line(p.x,p.y,q.x,q.y,3.,c);
    }
}
fn tutorial_text(t:f32){
    let msg=match t as u32{
        0..=3=>"欢迎回到 Phigros！",
        4..=7=>"左上角是暂停键，连续点击两次将暂停游戏",
        8..=11=>"右上角是分数，歌曲信息与难度在屏幕下方",
        12..=16=>"位于屏幕中央的是判定线，音符将落于判定线上",
        17..=31=>"Tap    与判定线重合时点击音符，或按 D F J K",
        35..=53=>"Hold    按住音符直到尾端消失，再松开",
        56..=75=>"Drag    接住音符即可，无需重复点击",
        77..=94=>"Flick    与判定线重合时向任意方向滑动，或敲击按键",
        95..=101=>"判定线还会移动、旋转、出现和消失",
        102..=106=>"试着把所有操作组合起来！",
        _=>return,
    };
    let b=bounds();let cx=b.center().x;
    quad(cx-494.,b.y+151.,988.,62.,17.,a(BLACK,0.62));center(msg,cx,b.y+182.,27.,WHITE);
}
