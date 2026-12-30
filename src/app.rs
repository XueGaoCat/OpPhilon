use crate::{audio,data,play,ui,video};
#[path = "announcements.rs"]
pub(crate) mod announcements;
#[path = "caps.rs"]
mod caps;
#[path = "chapters.rs"]
mod chapters;
#[path = "check.rs"]
mod check;
#[path = "motion.rs"]
mod motion;
#[path = "events.rs"]
mod events;
#[path = "library.rs"]
mod library;
#[path = "saturn.rs"]
mod saturn;
#[path = "settings.rs"]
mod settings;
#[path = "skins_ui.rs"]
mod skins_ui;
#[path = "fonts_ui.rs"]
mod fonts_ui;
#[path = "safe_area.rs"]
mod safe_area;
#[path = "file_picker.rs"]
pub(crate) mod file_picker;
#[path = "search.rs"]
mod search;
#[path = "custom.rs"]
mod custom;
#[path = "stage.rs"]
mod stage;
#[path = "workshop.rs"]
mod workshop;
#[path = "online/mod.rs"]
mod online;

use audio::Audio;
use data::{Data,Profile,grade};
use library::Library;
use macroquad::prelude::*;
use play::{Play,Stats};
use settings::Settings;
use stage::Stage;
use ui::{BLUE as CYAN_LIGHT,*};
use video::Video;
use std::{fs,path::Path};

#[derive(Copy,Clone,PartialEq,Eq,Debug)]
enum Scene {
    Boot,Dsp,Splash(u8),Turn,Loading,Chapters,Songs,PhiraOnline,Online,CourseStart,CourseEnd,
    Settings,SkinsPage,FontsPage,SafeArea,Fix,Ready,Game,Pause,Countdown,Results,Event(u8),Movie(u8),
    Credits,SaturnBoot,Saturn,Replay,Black,Menu,
    Ch8,Ch9,Ch9P2,Ch9Fake,Puzzle,Deduct,DeductEnd,DsIntro,
}
use Scene::*;
struct App {
    db:Data,
    cfg:Profile,
    audio:Audio,
    scene:Scene,
    entered:f64,
    page_time:f32,
    toast:Option<(String,f64)>,
    lib:Library,
    board:announcements::Board,
    workshop:workshop::Browser,
    multi:online::Multiplayer,
    settings:Settings,
    skins:skins_ui::Skins,
    fonts:fonts_ui::FontMenu,
    area:safe_area::Editor,
    imports:custom::Imports,
    picker:file_picker::Picker,
    caps:caps::Caps,
    stage:Stage,
    saturn:saturn::Saturn,
    video:Option<Video>,
    credits_pos:f32,
    hold:f32,
    intro_tip:usize,
    rks:f32,
    quit:bool,
    gallery:bool,
    temporary:bool,
    full:bool,
    return_to:Scene,
    event_return:Scene,
    loading_to:Scene,
    loading_image:usize,
    story_tools:bool,
    id_until:f64,
    rehearsal:Option<Profile>,
    wipe:Option<Snapshot>,
    packs:Vec<std::path::PathBuf>,
}
impl App {
    fn new(mut db:Data,gallery:bool,smoke:bool,muted:bool)->Self{
        let temporary=gallery||smoke;
        if !temporary{
            for s in crate::phira::Depot::default().songs(){db.add_phira(s);}
            for s in crate::phira::Depot::custom().songs(){db.add_custom(s);}
        }
        let mut cfg=if temporary{Profile::default()}else{Profile::load(&db)};
        if temporary{cfg.restore_selection(&db);}
        let font_error=match crate::typeface::Family::load(&cfg.font){
            Ok(family)=>{ui::set_font(family);None}
            Err(e)=>{
                cfg.font=crate::typeface::NOTO.into();
                ui::set_font(crate::typeface::Family::noto());
                Some(e)
            }
        };
        let skin_error=crate::skin::activate(cfg.skin.as_deref()).err();
        if skin_error.is_some(){cfg.skin=None;}
        let rks=cfg.rks(&db.songs);
        let lib=Library::new(&db,&cfg);
        let mut audio=Audio::new(cfg.buffer, muted||temporary);
        if !audio.available() && cfg.buffer!=0 { audio.reopen(0); }
        let intro_tip=rand::gen_range(0,db.tips.len());
        Self {db,cfg,rks,lib,audio,scene:Boot,entered:get_time(),page_time:0.,board:Default::default(),workshop:Default::default(),multi:Default::default(),
            toast:font_error.map(|e|format!("已切回 Noto Sans SC。{e}"))
                .or_else(||skin_error.map(|e|format!("已切回默认材质。{e}")))
                .map(|text|(text,get_time()+10.)),skins:Default::default(),settings:Settings::default(),caps:caps::Caps::default(),stage:Stage::default(),saturn:saturn::Saturn::default(),
            fonts:Default::default(),area:Default::default(),imports:Default::default(),picker:Default::default(),
            credits_pos:-1.,hold:0.,video:None,intro_tip,quit:false,gallery,full:false,return_to:Chapters,loading_to:Chapters,
            story_tools:false,id_until:0.,loading_image:0,rehearsal:None,temporary,event_return:Replay,wipe:None,packs:vec![]}
    }
    fn save(&mut self){
        if let Err(e)=self.try_save(){self.notice(format!("保存失败  {e}"));}
    }
    fn try_save(&mut self)->std::io::Result<()>{
        if self.temporary||self.rehearsal.is_some() {return Ok(());}
        let lib=self.multi.library().unwrap_or(&self.lib);
        self.cfg.chapter=lib.chapter;
        self.cfg.last_song=lib.song;
        self.cfg.chapter_image.clone_from(&self.db.chapters[lib.chapter].image);
        self.cfg.last_song_id.clone_from(&self.db.songs[lib.song].id);
        self.cfg.background_id.clone_from(&self.db.songs[self.cfg.background].id);
        self.cfg.order=lib.order;self.cfg.reverse=lib.reverse;
        self.cfg.difficulty=self.db.songs[lib.song].charts[lib.diff].key_name().to_owned();
        self.cfg.save()
    }
    fn notice(&mut self,s:impl Into<String>){self.toast=Some((s.into(),get_time()+3.));}
    fn choose_packs(&mut self){
        if !cfg!(feature="public") && Path::new("src/app.rs").is_file() && Path::new("Cargo.toml").is_file(){
            self.notice("开发版直接使用本地素材。请在 Public 版中导入分包。");return;
        }
        self.picker.open(file_picker::Kind::Packs);
    }
    fn sound(&self,name:&str){self.audio.fx(name,self.cfg.effects);}
    // The wave crosses scene changes continuously. Snapshot mode fixes its phase.
    fn grid_time(&self)->f32{if self.gallery{self.page_time}else{get_time() as f32}}
    fn load_page(&mut self,to:Scene){
        self.loading_to=to;
        self.go(if self.gallery{to}else{Turn});
    }
    fn go(&mut self,to:Scene){
        let from=self.scene;
        if from==Settings && to!=Settings && let Some(before)=self.settings.editing.take(){
            self.cfg=before;
        }
        // The song list hands over to the chart-introduction page with a
        // diagonal wipe; keep the page that was just on screen for it.
        self.wipe=if to==Turn || (to==Ready && from==Songs) {ui::grab_viewport()}else{None};
        set_layout(match to {
            Game|Pause|Countdown=>Layout::Play,
            Turn if layout()==Layout::Play=>Layout::Wide,
            Turn=>layout(),
            Songs|Chapters|Ready|CourseStart|Loading|Online=>Layout::Center,
            Settings=>Layout::Top,
            _=>Layout::Wide
        });
        if layout()==Layout::Play{play_area::activate(self.cfg.play_area);}
        self.scene=to;self.page_time=0.;self.entered=get_time();
        cancel_pointer();
        self.id_until=0.;
        self.video=None;
        self.hold=0.;
        if !matches!(to,Pause|Countdown|Game) && !matches!((from,to),(Chapters,Settings)|(Settings,Chapters)|(Settings,Fix)|(Fix,Settings)){
            self.audio.stop();
        }
        match to {
            Splash(n)=>self.audio.bgm(match n {2=>"TouchToStart0",3=>"NewSplashSceneBGM",_=>"SplashScene4BGM"}),
            Chapters=>{
                self.lib.search.clear();
                self.audio.bgm("ChapterSelect0");self.lib.challenge=false;self.lib.picks.clear();self.lib.detail=false;
                self.lib.refresh_stats(&self.db,&self.cfg);
                self.board=Default::default();
            },
            Loading=>{
                self.intro_tip=rand::gen_range(0,self.db.tips.len());
                let all=&self.db.chapters[0].members;
                self.loading_image=if all.is_empty(){self.db.find("Introduction")}else{all[rand::gen_range(0,all.len())]};
            }
            Songs=>{
                // The previous gesture and its velocity belong to the old
                // screen. Reopen on the song that was actually selected.
                self.lib.settle(&self.db);
                self.lib.last_move=get_time()-0.24;self.lib.preview=None;self.lib.detail=false;
            },
            Settings=>{
                self.settings.calibrate=self.settings.tab==0;
                self.settings.calibration_marks.clear();
                self.settings.last_phase=None;
                self.audio.bgm(if self.settings.calibrate{"Calibration"}else{"ChapterSelect0"});
            }
            Credits=>{self.credits_pos=-1.;self.audio.bgm("AboutUs0");}
            Fix=>self.audio.stop(),
            SaturnBoot=>{self.saturn=Default::default();self.sound("SaturnOSLaunch");}
            Saturn|Replay=>{
                if to==Replay{self.event_return=Replay;}
                self.audio.bgm("Collecation0");
            }
            Event(id)=>self.init_event(id),
            Movie(id)=>self.movie_start(id),
            Results|CourseEnd=>{
                if crate::skin::with_active(|s|s.is_some_and(|s|s.sound(3).is_some())){
                    self.audio.skin_fx(3,self.cfg.music,None);
                }else{self.audio.bgm(&format!("LevelOver{}",self.stage.current.1.min(3)));}
            },
            Pause=>self.audio.pause(true),
            Game if matches!(from,Countdown|Pause)=>self.audio.pause(false),
            Ch8=>{ self.lib.chapter=self.db.chapters.iter().position(|c|c.image=="MainStory8_2").unwrap_or(0); }
            Ch9|Ch9P2=>{ self.lib.chapter=self.db.chapters.iter().position(|c|c.image=="MainStory9").unwrap_or(0); }
            DsIntro=>{ self.caps.vstage=0; }
            Deduct=>{ self.caps.deduct=0; self.caps.deduct_clock=0.; }
            DeductEnd=>{ self.caps.vstage=0; self.caps.vbase=0.; self.caps.hold_skip=0.; self.video=Some(Video::open("assets/video/AfterDeductionVideo.mp4")); }
            _=>{}
        }
    }
    fn open_settings(&mut self,tab:usize) {
        self.return_to=self.scene;
        self.settings=Settings{tab,filter:self.lib.diff.min(3),..Default::default()};
        self.load_page(Settings);
    }
    fn toggle_player_id(&mut self){
        self.id_until=if get_time()<self.id_until{0.}else{get_time()+3.5};
        self.sound("Tap1");
    }
    fn profile(&self)->bool{self.profile_scaled(W/1920.)}
    fn profile_scaled(&self,u:f32)->bool{
        let name=if self.id_until>get_time(){"ID  LOCAL"}else{&self.cfg.name};
        let width=(text_width(name,48.*u)+78.*u).clamp(224.*u,554.*u);
        let (x,y)=(ui::canvas_right(),top());
        let bar=Plate::top(x-276.*u-width,y+30.*u,width+323.*u,105.*u);
        bar.fill(BLACK);
        middle(name,bar.x+width*0.5+3.*u,bar.cy()+u,48.*u,width-45.*u,WHITE);
        let avatar=Plate::top(x-276.3*u,y+22.5*u,210.*u-slant(120.*u),120.*u);
        avatar.shadow(23.*u,0.66);
        avatar.cover(&self.db.avatars[self.cfg.avatar],WHITE);
        if self.cfg.challenge>0 {
            let (cx,cy)=(x-57.*u,y+61.*u);
            let tint=stage::course_rank(self.cfg.challenge).1;
            for i in 1..=8 {
                let r=i as f32*u;
                Plate::new(cx-24.*u-2.*r,cy-8.*u-2.*r,48.*u+4.*r,20.*u+4.*r).fill(a(WHITE,0.018));
            }
            let badge=Plate::new(cx-30.*u,y+58.*u,60.*u,21.6*u);
            badge.fill(a(tint,0.32));
            for dx in [0.,badge.w-2.6*u]{badge.col(dx,2.6*u).fill(tint);}
            middle(&self.cfg.challenge_level.to_string(),cx,cy,36.*u,55.*u,WHITE);
        }
        let rks=Plate::top(x-115.*u,y+95.*u,111.4*u,32.*u);
        rks.fill(WHITE);
        rks.caption(&format!("{:.2}",self.rks),30.*u,INK);
        bar.clicked()||avatar.clicked()
    }
    fn draw(&mut self){
        let before=self.scene;
        self.poll_online();
        if before!=self.scene{set_camera(&camera());}
        self.poll_install();
        if self.import_overlay(){return;}
        if self.local_import(){return;}
        let t=self.page_time;
        let drawn=self.scene;
        if key(KeyCode::F11){ self.full=!self.full;set_fullscreen(self.full); }
        if key(KeyCode::F1) && !self.multi.active() && !matches!(self.scene,Game|Pause|Countdown|Ready|CourseStart|Movie(_)|Online) {
            self.go(if self.scene==Menu {Chapters}else{Menu});
        }
        self.audio.tick(&self.cfg,if matches!(self.scene,Game|Countdown|Pause|Movie(_)|Fix)||self.scene==Settings&&self.settings.calibrate{1.}else{0.42});
        match self.scene {
            Boot=>{
                clear_background(BLACK);
                if t<1.35 {icon("Logopit_1551599744471",800.,450.,1150.,a(WHITE,ease(t*3.))); }
                else { let b=bounds(); image("zh_CN",b.x,b.y,b.w,b.h,WHITE); }
                if t>3.4||hit(){self.go(Dsp);}
            }
            Dsp=>{
                center(if self.audio.available(){"正在初始化音频设备…"}else{"当前为静音模式"},800.,762.,26.,WHITE);
                loading_marks(t);
                if t>0.55||hit() {self.go(Splash(self.cfg.splash));}
            }
            Splash(n)=>self.splash(n),
            Turn=>{
                if let Some(frame)=&self.wipe{frame.draw(-180.,1.-smooth(t/0.5));}
                if t>=0.5 {self.go(if self.loading_to==Settings{Settings}else{Loading});}
            }
            Loading=>{
                let b=bounds();
                let fade=1.-smooth((t-2.84)/0.49);
                let k=smooth((t-1.03)/1.81);
                image(&self.db.songs[self.loading_image].cover,b.x,b.y,b.w,b.h,a(WHITE,k));
                gradient(b.x,b.y,b.w,b.h*0.2,0.,a(BLACK,0.38*k),a(BLACK,0.0));
                gradient(b.x,b.y+b.h*0.4,b.w,b.h*0.6,0.,a(BLACK,0.0),a(BLACK,0.92*k));
                let info=smooth((t-0.38)/1.89);
                let scale=1.+0.25*tablet();
                fit(&format!("Tip: {}",self.db.tips[self.intro_tip]),b.x+84.*scale,bottom()-65.*scale,25.*scale,(b.w-168.*scale).clamp(400.,1125.),a(WHITE,info));
                loading_tag(t-0.15,scale,info,0.);
                if fade<1.{draw_rectangle(b.x,b.y,b.w,b.h,a(BLACK,1.-fade));}
                if t>=3.33||t>0.28&&hit(){self.go(self.loading_to);}
            }
            Chapters=>self.chapters(),
            Online=>self.online_screen(),
            PhiraOnline=>self.phira_online(),
            Songs=>self.songs(),
            Ready|CourseStart=>self.ready(),
            Game|Pause|Countdown=>self.game(),
            Results=>self.results(),
            CourseEnd=>self.course_end(),
            Settings=>self.settings_screen(),
            SkinsPage=>self.skin_screen(),
            FontsPage=>self.font_screen(),
            SafeArea=>self.safe_area_screen(),
            Fix=>self.fix(),
            Credits=>self.credits(),
            Event(27)=>self.df_event(),
            Event(32)=>self.ds_unlock(),
            Event(i)=>self.event(i),
            Movie(i)=>self.movie(i),
            SaturnBoot=>self.saturn_boot(),
            Saturn=>self.saturn_screen(),
            Replay=>self.replay(),
            Ch8=>self.ch8(),
            Ch9|Ch9P2=>self.ch9(),
            Ch9Fake=>self.ch9_fake(),
            Puzzle=>self.puzzle(),
            Deduct=>self.deduct(),
            DeductEnd=>self.deduct_end(),
            DsIntro=>self.ds_intro(),
            Menu=>self.menu(),
            Black=>if t>0.6||hit(){self.go(Chapters)},
        }
        if self.scene==drawn && !matches!(drawn,Game|Countdown|Pause|Movie(_)|Boot|Black|Ready|CourseStart|Turn|Loading) {
            let duration=if matches!(drawn,Chapters|Songs|Settings){0.75}else{0.28};
            if t<duration {
                let b=bounds();
                draw_rectangle(b.x,b.y,b.w,b.h,a(BLACK,1.-smooth(t/duration)));
            }
        }
        if self.rehearsal.is_some() && matches!(self.scene,Chapters|Songs|Settings|Saturn) {
            let p=Plate::new(720.,854.,181.,39.);
            p.fill(a(BLACK,0.65));p.caption("重演  /  ON",18.,CYAN_LIGHT);
        }
        if let Some((text,until))=&self.toast {
            let left=(*until-get_time()) as f32;
            if left>0. {
                quad(335.,770.,930.,62.,16.,a(BLACK,(left*3.).min(0.82)));
                middle(text,800.,801.,24.,875.,a(WHITE,left*4.));
            }
        }
    }
}
fn loading_marks(t:f32){
    let b=bounds();
    for i in 0..3 {
        quad(b.right()-140.+24.*i as f32,b.bottom()-65.,19.,17.,5.,a(WHITE,0.35+0.55*(t*7.-i as f32*1.25).sin().max(0.)));
    }
}
// One 70-frame cycle at 60 fps. Both halves meet with zero velocity.
fn loader_sweep(t:f32)->(f32,f32){
    let phase=t.rem_euclid(7./6.);
    if phase<0.5 {(0.,ease(2.*phase))}
    else {(((phase-0.5)*2.).min(1.).powi(3),1.)}
}
fn loading_tag(t:f32,scale:f32,alpha:f32,dx:f32){
    if alpha<=0.001{return;}
    let (w,h)=(158.*scale,41.*scale);
    let (x,y)=(ui::canvas_right()-84.*scale-w+dx,bottom()-50.*scale-h);
    let (l,r)=loader_sweep(t);
    let label=|from:f32,to:f32,tint:Color|{
        if to>from{
            clip_rect(Rect::new(x+w*from,y,w*(to-from),h),||
                center("Loading...",x+w*0.5,y+h*0.5,27.5*scale,a(tint,alpha)));
        }
    };
    label(0.,l,WHITE);
    label(r,1.,WHITE);
    if r>l{
        draw_rectangle(x+l*w,y,(r-l)*w,h,a(WHITE,alpha));
        label(l,r,INK);
    }
}
/// `--size WxH` / `--resolution WxH` (or `=WxH`) opens the window at any
/// resolution. The logical canvas adapts to the resulting aspect ratio.
fn requested_window()->Option<(u32,u32)>{
    let args=std::env::args().collect::<Vec<_>>();
    let mut i=0;
    while i<args.len(){
        let value=if let Some(v)=args[i].strip_prefix("--size=").or_else(||args[i].strip_prefix("--resolution=")){
            Some(v.to_owned())
        }else if matches!(args[i].as_str(),"--size"|"--resolution")&&i+1<args.len(){
            i+=1;Some(args[i].clone())
        }else{None};
        if let Some(value)=value{
            let value=value.to_ascii_lowercase();
            if let Some((w,h))=value.split_once('x')
                && let (Ok(w),Ok(h))=(w.parse::<u32>(),h.parse::<u32>())
                && (320..=7680).contains(&w)&&(240..=4320).contains(&h){
                return Some((w,h));
            }
        }
        i+=1;
    }
    None
}
fn local_assets_near() -> bool {
    if Path::new("assets/catalog.json").is_file(){return true;}
    if let Ok(exe)=std::env::current_exe(){
        for dir in exe.ancestors().skip(1).take(4){
            if dir.join("assets/catalog.json").is_file(){return true;}
        }
    }
    false
}
fn conf()->Conf {
    let args=std::env::args().collect::<Vec<_>>();
    let public=cfg!(feature="public")||args.iter().any(|a|matches!(a.split('=').next(),Some("--public"|"--data-dir"|"--import"|"--pack")))||!local_assets_near();
    let (window_width,window_height)=requested_window().unwrap_or((1280,if args.iter().any(|a|a=="--tablet"){958}else{720}));
    Conf{window_title:if public{"OpPhilon  /  4.1.0  ·  Public".into()}else{"OpPhilon  /  4.1.0  ·  Local".into()},window_width:window_width as i32,window_height:window_height as i32,
        // On Windows the manifest requests native per-monitor pixels before
        // the first window. Keep macroquad's extra logical DPI division off,
        // so GL viewports, screenshots, pointer positions and clips all agree.
        window_resizable:true, high_dpi:false,sample_count:4,
        fullscreen:cfg!(target_os="android"),..Default::default()}
}

fn project_root(){
    if cfg!(feature="public"){return;}
    if Path::new("assets/catalog.json").exists(){return;}
    if let Ok(exe)=std::env::current_exe(){
        for dir in exe.ancestors().skip(1).take(4) {
            if dir.join("assets/catalog.json").is_file(){let _=std::env::set_current_dir(dir);break;}
        }
    }
}

pub(crate) fn run(){
    macroquad::Window::from_config(conf(), run_app());
}

async fn run_app(){
    project_root();
    let args=std::env::args().collect::<Vec<_>>();
    let gallery=args.iter().any(|x|x=="--gallery");
    let check_phira=args.iter().any(|x|x=="--phira-check");
    let smoke=args.iter().any(|x|x=="--smoke");
    let mute=args.iter().any(|x|x=="--mute");
    let scene=args.windows(2).find(|w|w[0]=="--scene").and_then(|w|w[1].parse::<u8>().ok());
    // Public builds carry no game assets. A developer checkout with
    // assets/catalog.json keeps using its tree; otherwise the working
    // directory becomes the writable data root and an AssetsPack is imported
    // before the normal game starts.
    let runtime=loop{
        match crate::assets_pack::prepare(){
            Ok(runtime)=>break runtime,
            Err(e)=>{
                eprintln!("{e}");
                #[cfg(any(target_os="android",target_os="ios"))]
                if crate::assets_pack::retry_storage(&e).await{continue;}
                return;
            }
        }
    };
    if smoke{check::begin_log();}
    if runtime.needs_pack {
        if gallery||smoke||check_phira {
            eprintln!("AssetsPack required: run the app without --gallery/--smoke and import a pack first (data root: {})",runtime.root.display());
            return;
        }
        if !crate::assets_pack::import_screen(&runtime,runtime.pending.clone(),None).await{return;}
    }
    let data=loop{
        match Data::load(){
            Ok(data)=>break data,
            Err(e)=>{
                eprintln!("{e}");
                if smoke{panic!("Failed to read development assets: {e}");}
                if gallery||check_phira{return;}
                if crate::assets_pack::import_screen(&runtime,vec![],Some(e)).await{continue;}
                return;
            }
        }
    };
    rand::srand(if gallery||smoke{162}else{macroquad::miniquad::date::now().to_bits()});
    let preview_online=args.iter().any(|arg|arg=="--online-preview");
    let check_online=args.iter().any(|arg|arg=="--multiplayer-check");
    let mut app=App::new(data,gallery,smoke||check_phira||preview_online||check_online,mute);
    #[cfg(any(target_os="windows",target_os="linux",target_os="macos"))]
    if check_online{app.check_multiplayer().await;return;}
    if check_phira{app.check_live_art().await;return;}
    if smoke{app.check_ui().await;return;}
    app.story_tools=args.iter().any(|s|s=="--story-tools");
    if preview_online{app.online_preview().await;return;}
    if gallery { app.gallery().await;return; }
    if args.iter().any(|arg|arg=="--multiplayer"){
        app.open_multiplayer();
    }else if args.iter().any(|arg|arg=="--noise"){
        if let Some(i)=app.db.songs.iter().position(|s|s.title=="ハテ"){
            let ch=app.db.chapters.iter().position(|c|c.image=="MainStory9"&&c.members.contains(&i)).unwrap_or(0);
            app.lib.chapter=ch;
            app.lib.song=i;
            app.lib.diff=app.db.songs[i].diff("IN");
            app.lib.sort(&app.db,&app.cfg);
            app.lib.deck.reset(ch,app.db.chapters.len());
            app.go(Songs);
        }
    }else if let Some(pos)=args.iter().position(|s|s=="--phira"){
        if let Some(query)=args.get(pos+1).filter(|s|!s.starts_with("--")){app.workshop.search.clone_from(query);}
        app.open_phira();
    }else if let Some(id)=scene {app.jump(id);}
    prevent_quit();
    loop {
        clear_background(BLACK);begin();
        app.page_time=(get_time()-app.entered) as f32;
        app.draw();
        if key(KeyCode::F12){screenshot("capture");}
        if is_quit_requested() || app.quit{
            if let Some(before)=app.settings.editing.take(){app.cfg=before;}
            app.save();break;
        }
        next_frame().await;
        if !app.packs.is_empty(){
            let files=std::mem::take(&mut app.packs);
            if let Err(e)=app.try_save(){app.notice(format!("无法保存进度，已暂停导入  {e}"));continue;}
            let (story,full)=(app.story_tools,app.full);
            // Release open music, videos and textures before switching packs.
            drop(app);
            ui::reset_assets();
            if !crate::assets_pack::import_screen(&runtime,files,None).await{return;}
            let db=loop{
                match Data::load(){
                    Ok(data)=>break data,
                    Err(e)=>if !crate::assets_pack::import_screen(&runtime,vec![],Some(e)).await{return;},
                }
            };
            app=App::new(db,false,false,mute);
            app.story_tools=story;
            app.full=full;
            app.go(Chapters);
            cancel_pointer();
        }
    }
}
fn screenshot(name:&str) {
    if fs::create_dir_all("preview").is_ok() {
        ui::opaque_frame().export_png(&format!("preview/{name}.png"));
    }
}
