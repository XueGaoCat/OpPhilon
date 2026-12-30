//! Run with --smoke to exercise real camera, pointer, rendering and transitions.
//! The temporary profile never reads or writes the player's save. Durations of
//! loading screens and songs are advanced explicitly rather than slept through.
use super::*;
use std::io::Write;

const LOG:&str="target/smoke.log";

/// Portable builds may run without access to the user's system TEMP folder.
/// Put each fixture beside the other local smoke-test output.
pub(super) fn scratch(prefix:&str)->tempfile::TempDir{
    let root=std::env::current_dir().unwrap().join("target");
    fs::create_dir_all(&root).expect("test output directory");
    tempfile::Builder::new().prefix(prefix).tempdir_in(root).expect("test fixture directory")
}

pub fn begin_log(){
    fs::create_dir_all("target").expect("target");
    fs::write(LOG,"OpPhilon UI smoke test\n").expect("smoke log");
    std::panic::set_hook(Box::new(|info|log(&format!("FAILED {info}\n{}",std::backtrace::Backtrace::force_capture()))));
}

fn log(message:&str){
    if let Ok(mut f)=fs::OpenOptions::new().append(true).open(LOG){let _=writeln!(f,"{message}");}
    eprintln!("{message}");
}

impl App{
    pub(super) async fn pointer_frame(&mut self,p:Vec2,down:bool,press:bool,release:bool,t:f32){
        clear_background(BLACK);
        begin_pointer(p,down,press,release);
        self.page_time=t;
        self.draw();
        next_frame().await;
    }

    pub(super) async fn inspect(&mut self,t:f32){
        self.pointer_frame(motion::idle_position(),false,false,false,t).await;
    }

    pub(super) async fn tap(&mut self,x:f32,y:f32){
        let pos=vec2(x,y);
        self.pointer_frame(pos,true,true,false,1.1).await;
        self.pointer_frame(pos,false,false,true,1.14).await;
    }

    async fn settle(&mut self){
        if self.settings.tab_from.is_some(){
            let t=self.settings.tab_start+0.6;
            self.inspect(t).await;
        }
    }

    async fn swipe(&mut self,a:Vec2,b:Vec2){
        self.pointer_frame(a,true,true,false,1.1).await;
        for i in 1..=4{
            self.pointer_frame(a.lerp(b,i as f32/4.),true,false,false,1.1+0.02*i as f32).await;
        }
        self.pointer_frame(b,false,false,true,1.2).await;
    }

    #[track_caller]
    fn expect(&self,s:Scene){assert_eq!(self.scene,s,"scene, last notice = {:?}",self.toast);}

    async fn finish_transition(&mut self,target:Scene){
        self.expect(Turn);self.inspect(0.52).await;
        if target!=Settings {self.expect(Loading);self.inspect(3.4).await;}
        self.expect(target);self.inspect(0.85).await;
    }

    async fn wait_for_play(&mut self){
        assert!(matches!(self.scene,Ready|CourseStart));
        for _ in 0..150 {
            self.inspect(5.1).await;
            if !matches!(self.scene,Ready|CourseStart){break;}
        }
        self.expect(Game);
        assert!(self.stage.length>0.);
        assert!(self.stage.play.is_some());
    }

    async fn complete_auto(&mut self){
        self.expect(Game);
        assert!(self.stage.auto);
        self.stage.time=self.stage.length+1.;
        self.inspect(1.).await;
        let stats=self.stage.results.last().expect("score");
        assert_eq!(stats.score,1_000_000);
        assert_eq!(stats.perfect,stats.total);
    }

    async fn check_nav(&mut self){
        self.expect(Boot);self.inspect(3.6).await;
        self.expect(Dsp);self.inspect(0.7).await;
        self.expect(Splash(self.cfg.splash));self.tap(810.,445.).await;
        self.finish_transition(Chapters).await;
        self.tap(610.,450.).await;
        self.expect(Chapters);
        self.swipe(vec2(1240.,428.),vec2(950.,428.)).await;
        assert!(self.lib.deck.offset.pos>250.);
        assert_eq!(self.lib.chapter,0);
        self.lib.deck.reset(0,self.db.chapters.len());
        self.tap(1010.,560.).await;
        self.expect(Chapters);assert_eq!(self.lib.chapter,1);
        for _ in 0..40{self.lib.deck.tick(1,self.db.chapters.len(),0.025);}
        self.tap(920.,741.).await;
        self.finish_transition(Songs).await;
        assert!(!self.lib.challenge);
        assert!(self.db.chapters[1].members.contains(&self.lib.song));
        self.tap(58.,55.).await;
        self.finish_transition(Chapters).await;
        assert_eq!(self.lib.chapter,1);
        self.tap(230.,446.).await;
        assert_eq!(self.lib.chapter,0);
        for _ in 0..40{self.lib.deck.tick(0,self.db.chapters.len(),0.025);}
        self.tap(162.,bottom()-60.).await;
        assert!(self.board.visible());
        for _ in 0..120 {
            if self.board.ready() {break;}
            self.inspect(1.2).await;
        }
        self.tap(1460.,108.).await;
        for _ in 0..120 {
            if !self.board.visible(){break;}
            self.inspect(1.2).await;
        }
        assert!(!self.board.visible());
        self.lib.song=self.db.find("Glaciaxion");
        self.lib.diff=2;
        self.tap(611.,724.).await;
        self.finish_transition(Songs).await;
        log("PASS boot / transition / pan / expand / Play / back / announcements");
        self.tap(225.,545.).await;
        assert_eq!(self.db.songs[self.lib.song].title,"Credits");
        self.tap(225.,53.).await;assert!(self.lib.reverse);
        self.tap(225.,53.).await;assert!(!self.lib.reverse);
        for order in [1,2,3,0]{
            self.tap(300.,65.).await;assert_eq!(self.lib.order,order);
            assert_eq!(self.db.songs[self.lib.song].title,"Credits");
        }
        self.tap(722.,681.).await;
        assert_eq!(self.lib.diff,0);
        self.tap(904.,681.).await;
        assert_eq!(self.lib.diff,2);
        self.tap(715.,768.).await;assert!(self.cfg.mirror);
        self.tap(715.,768.).await;assert!(!self.cfg.mirror);
        let song=self.lib.song;
        self.tap(1100.,400.).await;assert_eq!(self.lib.song,song);assert!(!self.lib.detail);
        self.swipe(vec2(1150.,571.),vec2(1150.,259.)).await;
        assert_ne!(self.lib.song,song);
        self.select_song(self.db.find("Glaciaxion"));self.finish_transition(Songs).await;
        self.swipe(vec2(200.,630.),vec2(200.,350.)).await;
        assert_ne!(self.lib.song,self.db.find("Glaciaxion"));
        let old=self.lib.song;
        self.tap(601.,52.).await;
        assert!(self.lib.shuffling());
        assert_eq!(self.lib.song,old,"random must not teleport");
        for _ in 0..28{
            if !self.lib.shuffling(){break;}
            self.lib.tick_shuffle(&self.db,0.05);
            self.inspect(1.4).await;
        }
        assert!(!self.lib.shuffling()&&self.lib.centered());
        assert_ne!(self.lib.song,old);
        clear_background(BLACK);begin_pointer(motion::idle_position(),false,false,false);
        self.draw();screenshot("songs-toolbar");next_frame().await;
        log("PASS fixed selection / order / difficulty / mirror / artwork and list swipes / random");
    }

    async fn check_interrupted_song_scroll(&mut self){
        for (point,step,release) in [(vec2(215.,440.),motion::LIST_STEP,false),
            (vec2(1100.,496.),motion::COVER_HEIGHT,true)]{
            self.select_song(self.db.find("Glaciaxion"));self.finish_transition(Songs).await;
            assert!(self.lib.centered());
            let end=point-vec2(0.,step*0.48);
            self.pointer_frame(point,true,true,false,1.).await;
            self.pointer_frame(end,true,false,false,1.02).await;
            assert!(!self.lib.centered());
            if release{self.pointer_frame(end,false,false,true,1.04).await;}
            // On touch screens another finger can open Settings before the
            // first release is delivered. Also cover a fling after release.
            self.tap(718.,top()+52.).await;
            let selected=(self.lib.song,self.lib.diff);
            self.finish_transition(Settings).await;
            self.tap(58.,top()+55.).await;
            self.finish_transition(Songs).await;
            assert!(self.lib.centered(),"interrupted selection must settle on return");
            assert_eq!((self.lib.song,self.lib.diff),selected);
            assert_eq!(self.lib.preview,Some(selected));
            self.inspect(1.25).await;
            assert!(self.lib.centered());
        }
        log("PASS interrupted list drag / cover fling / settings restores selected song and preview");
    }

    async fn check_search(&mut self){
        self.select_song(self.db.find("Glaciaxion"));self.finish_transition(Songs).await;
        let total=self.lib.list.len();
        self.tap(1220.,155.).await;
        assert!(self.lib.search.editing());
        self.lib.search.text="gLaciaxion".into();
        self.lib.sort(&self.db,&self.cfg);
        self.tap(1472.,155.).await;
        assert!(!self.lib.search.editing());
        assert!(self.lib.detail);
        assert!(self.lib.list.len()<total&&self.lib.list.contains(&self.db.find("Glaciaxion")));
        self.tap(1472.,155.).await;
        assert!(!self.lib.detail);
        self.tap(718.,top()+52.).await;self.finish_transition(Settings).await;
        self.tap(58.,top()+55.).await;self.finish_transition(Songs).await;
        assert_eq!(self.lib.search.text,"gLaciaxion");
        assert!(self.lib.centered());
        self.lib.search.text="__no_such_track__".into();
        self.lib.sort(&self.db,&self.cfg);
        self.inspect(1.).await;
        assert!(self.lib.list.is_empty()&&self.lib.preview.is_none());
        self.tap(1507.,779.).await;self.expect(Songs);
        self.tap(1090.,443.).await;
        assert!(self.lib.search.text.is_empty()&&self.lib.centered());
        assert_eq!(self.lib.list.len(),total);
        self.inspect(1.1).await;
        let auto=self.lib.auto;
        self.tap(1290.,765.).await;assert_ne!(self.lib.auto,auto);
        self.tap(1290.,765.).await;assert_eq!(self.lib.auto,auto);
        log("PASS song search / filtered settings return / no stale preview or play / clear / detail / auto");
    }

    async fn check_random_branches(&mut self){
        let Some(id)=self.db.songs.iter().position(|song|song.id==data::RANDOM_ID)else{return;};
        let branch_counts=[[277,281,285,275,286,281],[603,607,595,624,603,601],[734,711,742,773,723,745]];
        let auto=self.lib.auto;
        self.lib.auto=true;
        self.select_song(id);self.finish_transition(Songs).await;
        self.tap(1104.,250.).await;
        self.expect(Songs);
        self.swipe(vec2(1132.,400.),vec2(1132.,155.)).await;
        self.expect(Songs);
        self.select_song(id);self.finish_transition(Songs).await;
        for d in 0..3{
            self.tap([727.,818.,912.][d],680.).await;
            assert_eq!(self.lib.diff,d);
            self.tap(1507.,779.).await;
            assert_eq!(self.stage.branch,None);
            assert_eq!(self.stage.track,self.db.songs[id].track(d));
            self.wait_for_play().await;self.complete_auto().await;
            assert_eq!(self.stage.results[0].total,[275,568,732][d]);
            self.tap(1540.,849.).await;self.finish_transition(Songs).await;
            for (i,x) in [859.,947.,1035.,1131.,1235.,1344.].iter().enumerate(){
                self.tap(*x,401.).await;
                self.expect(Ready);
                assert_eq!(self.stage.branch,Some(i));
                assert_eq!(self.stage.current,(id,d));
                assert_eq!(self.stage.track,self.db.songs[id].variants[i].audio);
                self.wait_for_play().await;self.complete_auto().await;
                assert_eq!(self.stage.results[0].total,branch_counts[d][i]);
                self.tap(1540.,849.).await;self.finish_transition(Songs).await;
            }
        }
        let button=vec2(601.,44.);
        self.pointer_frame(button,true,true,false,1.).await;
        self.pointer_frame(button,true,false,false,1.25).await;
        self.expect(Songs);
        self.pointer_frame(button,true,false,false,1.82).await;
        self.expect(Ready);
        let branch=self.stage.branch.expect("long press should draw a branch");
        assert!(branch<6);
        self.pointer_frame(button,false,false,true,0.05).await;
        assert_eq!(self.lib.song,id);
        self.wait_for_play().await;self.complete_auto().await;
        assert_eq!(self.stage.results[0].total,branch_counts[2][branch]);
        clear_background(BLACK);begin_pointer(motion::idle_position(),false,false,false);
        self.page_time=2.;self.draw();screenshot("random-branch");next_frame().await;
        self.tap(58.,55.).await;
        assert_eq!(self.stage.branch,Some(branch));
        assert_eq!(self.stage.track,self.db.songs[id].variants[branch].audio);
        self.wait_for_play().await;self.complete_auto().await;
        self.tap(1540.,849.).await;self.finish_transition(Songs).await;
        self.tap(601.,52.).await;assert!(self.lib.shuffling());
        self.tap(718.,52.).await;self.finish_transition(Settings).await;
        self.tap(58.,55.).await;self.finish_transition(Songs).await;
        assert!(self.lib.centered()&&!self.lib.shuffling());
        self.lib.auto=auto;
        log("PASS Random / 3 regular and 18 letter branches / matched audio and notes / long press / retry / shuffle interruption");
    }

    async fn check_area_editor(&mut self){
        use ui::play_area::{Aspect,PlayArea};
        let old=self.cfg.play_area;
        let note_scale=self.cfg.scale;
        self.tap(730.,384.).await;self.expect(SafeArea);
        self.tap(1475.,183.).await;
        assert_ne!(self.area.draft.system,old.system);
        self.tap(58.,55.).await;self.expect(Settings);
        assert_eq!(self.cfg.play_area,old);
        self.tap(730.,384.).await;self.expect(SafeArea);
        self.tap(1236.,268.).await;
        assert_eq!(self.area.draft.aspect,Aspect::Wide);
        self.swipe(vec2(62.,422.),vec2(125.,422.)).await;
        self.swipe(vec2(485.,642.),vec2(485.,611.)).await;
        self.swipe(vec2(1385.,353.),vec2(1284.,353.)).await;
        let area=self.area.draft;
        assert_eq!(area.margins,[8.,0.,0.,7.]);
        assert!((84.0..=85.5).contains(&area.scale));
        assert_eq!(self.cfg.play_area,old);
        self.tap(1266.,784.).await;self.expect(Settings);
        assert_eq!(self.cfg.play_area,area);
        assert_eq!(self.cfg.scale,note_scale);
        self.tap(730.,384.).await;self.expect(SafeArea);
        assert_eq!(self.area.draft,area);
        self.tap(1008.,784.).await;
        assert_eq!(self.area.draft,PlayArea::default());
        self.tap(58.,55.).await;self.expect(Settings);
        assert_eq!(self.cfg.play_area,area);
        log("PASS safe area / system / aspect / edge drags / scale / apply / reset / cancel");
    }

    async fn check_settings(&mut self){
        let song=self.lib.song;
        self.tap(718.,52.).await;self.finish_transition(Settings).await;
        let off=self.cfg.offset;
        self.pointer_frame(vec2(1434.,606.),true,true,false,0.67).await;
        assert_eq!(self.settings.calibration_marks.len(),1);
        let captured=self.settings.calibration_marks[0];
        assert!((captured.1-0.67).abs()<0.001);
        self.pointer_frame(vec2(1370.,494.),false,false,true,0.82).await;
        assert_eq!(self.settings.calibration_marks,[captured]);
        assert_eq!(self.cfg.offset,off);
        self.inspect(1.42).await;
        assert!(self.settings.calibration_marks.is_empty());
        self.tap(837.,238.).await;assert_eq!(self.cfg.offset,off+1.);
        assert!(self.settings.calibration_marks.is_empty());
        self.tap(265.,238.).await;assert_eq!(self.cfg.offset,off);
        self.check_area_editor().await;
        self.swipe(vec2(440.,445.),vec2(636.,445.)).await;
        assert!(self.cfg.scale>1.1);
        assert_eq!(self.settings.options.pos,0.);
        let volumes=(self.cfg.effects,self.cfg.music,self.cfg.hits);
        self.swipe(vec2(122.,713.),vec2(122.,189.)).await;
        assert!(self.settings.options.pos>500.);
        assert_eq!((self.cfg.effects,self.cfg.music,self.cfg.hits),volumes);
        self.tap(529.,55.).await;assert_eq!(self.settings.tab,1);
        self.settle().await;
        self.tap(1410.,161.).await;assert!(self.settings.editing.is_some());
        let avatar=self.cfg.avatar;
        self.tap(255.,269.).await;assert_eq!(self.settings.sub,1);
        self.tap(317.,193.).await;assert_eq!(self.cfg.avatar,avatar/24*24);
        self.tap(58.,55.).await;assert_eq!(self.cfg.avatar,avatar);
        self.expect(Settings);
        self.tap(722.,55.).await;assert_eq!(self.settings.tab,2);
        self.settle().await;
        self.tap(191.,854.).await;assert_eq!(self.settings.sub,8);
        self.tap(420.,510.).await;assert_eq!(self.cfg.hit_style,play::HitStyle::Square);
        self.tap(420.,510.).await;assert_eq!(self.cfg.hit_style,play::HitStyle::Classic);
        self.tap(962.,610.).await;assert_eq!(self.settings.sub,0);
        self.tap(588.,854.).await;self.expect(SkinsPage);
        if let Some(path)=std::env::var_os("OPPHILON_SMOKE_SKIN") {
            self.skins.import(path.into());
            let start=std::time::Instant::now();
            while !self.skins.smoke_import_done() {
                assert!(start.elapsed().as_secs()<10,"skin import timed out");
                self.inspect(1.1).await;
            }
            self.tap(1510.,780.).await;
            let id=self.cfg.skin.clone().expect("imported skin applied");
            assert!(crate::skin::with_active(|s|s.is_some_and(|s|s.info.name=="Aurora Test")));
            clear_background(BLACK);begin_pointer(motion::idle_position(),false,false,false);
            self.draw();screenshot("skins-manager");next_frame().await;
            self.tap(731.,54.).await;
            self.tap(925.,543.).await;
            assert!(self.cfg.skin.is_none());
            assert!(!crate::skin::installed().iter().any(|(key,_)|key==&id));
        }
        self.inspect(1.1).await;
        self.tap(58.,55.).await;self.expect(Settings);
        assert_eq!(self.settings.tab,2);
        self.tap(786.,856.).await;self.expect(FontsPage);
        self.tap(400.,330.).await;self.tap(1180.,783.).await;
        assert_eq!(self.cfg.font,crate::typeface::CLASSIC);
        self.tap(420.,231.).await;self.tap(1180.,783.).await;
        assert_eq!(self.cfg.font,crate::typeface::NOTO);
        self.tap(58.,55.).await;self.expect(Settings);
        self.tap(663.,531.).await;self.expect(Fix);
        self.tap(58.,55.).await;self.expect(Settings);assert_eq!(self.settings.tab,2);
        self.tap(58.,55.).await;self.finish_transition(Songs).await;
        assert_eq!(self.lib.song,song);
        self.cfg.scale=1.;
        log("PASS scroll without changing volume / calibration / profile rollback / FX / audio / return");
    }

    async fn check_play(&mut self){
        self.select_song(self.db.find("Glaciaxion"));
        self.finish_transition(Songs).await;
        self.lib.auto=true;
        self.cfg.low_res=true;
        self.tap(1507.,779.).await;self.expect(Ready);
        self.wait_for_play().await;
        let frame=play_area::current().expect("active gameplay viewport");
        assert!(frame.inset());
        assert_eq!(camera().viewport,Some(frame.gpu_viewport()));
        let physical=camera().world_to_screen(vec2(46.,54.));
        assert!(point(physical.x,physical.y).distance(vec2(46.,54.))<0.01);
        assert!(!bounds().contains(point(0.,0.)));
        self.stage.time=24.;
        self.inspect(0.4).await;
        self.gallery=true;
        fs::create_dir_all("target/ref").unwrap();
        clear_background(BLACK);
        begin_pointer(motion::idle_position(),false,false,false);
        self.draw();
        get_screen_data().export_png("target/ref/before-pause.png");
        next_frame().await;
        self.cfg.low_res=false;
        clear_background(BLACK);
        begin_pointer(motion::idle_position(),false,false,false);
        self.draw();
        get_screen_data().export_png("target/ref/full-resolution.png");
        next_frame().await;
        self.cfg.low_res=true;
        self.tap(46.,54.).await;self.expect(Game);
        self.tap(46.,54.).await;self.expect(Pause);
        let at=self.stage.time;
        self.inspect(0.8).await;assert_eq!(self.stage.time,at);
        assert!(self.stage.frozen.is_some());
        assert_eq!(camera().viewport,Some(frame.gpu_viewport()));
        clear_background(BLACK);begin_pointer(motion::idle_position(),false,false,false);
        self.draw();
        get_screen_data().export_png("target/ref/after-pause.png");
        next_frame().await;
        self.gallery=false;
        self.tap(982.,450.).await;self.expect(Countdown);
        self.inspect(2.9).await;self.expect(Countdown);
        assert_eq!(self.stage.time,at);
        self.inspect(3.1).await;self.expect(Game);
        assert_eq!(camera().viewport,Some(frame.gpu_viewport()));
        self.complete_auto().await;
        self.expect(Results);
        assert!(play_area::current().is_none());
        assert_eq!(self.cfg.plays,0);
        assert!(self.cfg.records.is_empty());
        self.tap(58.,55.).await;self.expect(Ready);
        self.cfg.low_res=false;
        self.cfg.play_area=Default::default();
        self.wait_for_play().await;
        assert!(!play_area::current().unwrap().inset());
        assert_eq!(self.stage.time,0.);
        self.complete_auto().await;
        self.tap(1540.,849.).await;self.finish_transition(Songs).await;
        self.tap(58.,55.).await;self.finish_transition(Chapters).await;
        log("PASS chart / low resolution / double tap / pause / countdown / results / retry");
    }

    async fn check_course(&mut self){
        self.tap(635.,642.).await;self.finish_transition(Songs).await;
        assert!(self.lib.challenge);
        self.tap(1507.,783.).await;self.expect(Songs);
        self.tap(1293.,681.).await;
        self.tap(1293.,681.).await;
        assert_eq!(self.lib.picks.len(),1);
        self.tap(808.,683.).await;
        self.tap(1293.,681.).await;
        assert_eq!(self.lib.picks.len(),2);
        self.tap(721.,681.).await;
        self.tap(1293.,681.).await;
        assert_eq!(self.lib.picks.len(),3);
        let all=self.lib.picks.clone();
        let selected=(self.lib.chapter,self.lib.song,self.lib.diff);
        self.tap(833.,54.).await;self.expect(SkinsPage);
        self.tap(58.,55.).await;self.expect(Songs);
        assert_eq!((self.lib.chapter,self.lib.song,self.lib.diff),selected);
        assert!(self.lib.challenge);
        assert_eq!(self.lib.picks,all);
        self.tap(912.,514.).await;assert_eq!(self.lib.picks,all);
        self.tap(773.,519.).await;
        assert_eq!(self.lib.picks,all[..2]);
        self.tap(1293.,681.).await;
        self.tap(1506.,780.).await;
        for (j,&expected) in all.iter().enumerate(){
            self.expect(CourseStart);
            assert_eq!(self.stage.current,expected);
            self.wait_for_play().await;
            self.complete_auto().await;
            assert_eq!(self.stage.results.len(),j+1);
        }
        self.expect(CourseEnd);
        assert_eq!(self.stage.score(),3_000_000);
        assert_eq!(self.cfg.challenge,0);
        self.tap(1540.,849.).await;assert!(self.stage.detail);
        self.tap(807.,755.).await;
        self.finish_transition(Songs).await;
        self.tap(58.,55.).await;self.finish_transition(Chapters).await;
        assert!(self.lib.picks.is_empty());assert!(!self.lib.challenge);
        log("PASS course / duplicate guard / Undo / three charts / 3000000 / two-stage summary");
    }

    async fn check_saturn(&mut self){
        self.tap(58.,55.).await;self.expect(SaturnBoot);
        self.inspect(2.1).await;self.expect(Saturn);
        self.tap(362.,223.).await;
        assert_eq!(self.saturn.folder,Some(1));
        self.inspect(1.1).await;
        self.tap(159.,375.).await;
        assert_eq!(self.cfg.read_files.len(),2);
        self.tap(137.,809.).await;
        assert!(self.saturn.folder.is_none());
        self.tap(1230.,490.).await;
        self.tap(330.,161.).await;self.inspect(1.).await;
        assert_eq!(self.cfg.viewed_art.len(),1);
        self.tap(701.,399.).await;
        self.tap(1364.,57.).await;
        self.tap(1230.,667.).await;
        assert!(self.saturn.confirm);
        self.tap(633.,571.).await;
        assert!(!self.saturn.confirm&&self.rehearsal.is_none());
        self.tap(1230.,667.).await;self.tap(910.,575.).await;
        assert!(self.rehearsal.is_some());
        let initial=self.cfg.mirror;
        self.cfg.mirror=!initial;
        self.tap(1230.,667.).await;self.tap(910.,575.).await;
        assert!(self.rehearsal.is_none());
        assert_eq!(self.cfg.mirror,initial);
        self.tap(1364.,57.).await;
        self.finish_transition(Chapters).await;
        log("PASS Saturn boot / two records / art / replay confirm, cancel and restore");
    }

    async fn check_replay(&mut self){
        self.toggle_replay();
        self.select_song(self.db.find("Spasmodic"));self.finish_transition(Songs).await;
        self.tap(1507.,781.).await;self.expect(Event(14));
        self.lib.auto=true;
        self.play_event(14);self.wait_for_play().await;
        self.complete_auto().await;self.expect(Results);
        self.tap(1541.,851.).await;self.finish_transition(Songs).await;
        self.toggle_replay();
        self.jump(16);
        self.tap(72.,55.).await;self.expect(Replay);
        self.jump(10);
        self.tap(722.,54.).await;self.tap(641.,614.).await;
        self.expect(Ready);assert!(self.stage.tutorial);
        self.wait_for_play().await;
        self.stage.auto=true;
        self.complete_auto().await;
        self.tap(1542.,844.).await;self.finish_transition(Settings).await;
        self.tap(59.,53.).await;self.finish_transition(Chapters).await;
        for id in [23,24,26,27,28,29,30,31,32,33,35,36,37]{
            self.jump(id);self.expect(Menu);
        }
        log("PASS event origin / tutorial return / 13 story-only scenes excluded");
    }

    async fn check_imports(&mut self){
        if self.db.original_songs==self.db.songs.len(){return;}
        self.lib=Library::new(&self.db,&Profile::default());
        self.jump(6);
        for (idx,(name,n)) in [("AllSong",346),("ExtraSP",14),("ExtraDL",3),("Phira",0),("Custom",0),("Single",143)].into_iter().enumerate(){
            assert_eq!(self.db.chapters[idx].image,name);
            assert_eq!(self.db.chapters[idx].members.len(),n);
        }
        self.lib.auto=true;
        for (idx,kind) in [(1,"SP"),(2,"DL")]{
            let x=1010.+(idx-1) as f32*motion::PITCH;
            self.tap(x,560.).await;
            assert_eq!(self.lib.chapter,idx);
            for _ in 0..40{self.lib.deck.tick(idx,self.db.chapters.len(),0.025);}
            self.tap(920.+(idx-1) as f32*motion::PITCH,741.).await;
            self.finish_transition(Songs).await;
            let c=&self.db.songs[self.lib.song].charts[self.lib.diff];
            assert_eq!(c.source,kind);
            if idx==2{assert_eq!(c.difficulty,"IN");assert_eq!(c.format,"RPE 130");}
            self.tap(1508.,780.).await;self.wait_for_play().await;
            self.stage.time=32.;self.inspect(0.55).await;
            self.complete_auto().await;
            self.tap(1541.,843.).await;self.finish_transition(Songs).await;
            self.tap(58.,55.).await;self.finish_transition(Chapters).await;
        }
        let ly=self.db.find("ENERGYSYNERGYMATRIX");
        self.select_song(ly);self.finish_transition(Songs).await;
        self.tap(839.,769.).await;
        let native=self.lib.diff;
        assert_eq!(self.db.songs[ly].charts[native].key_name(),"Legacy");
        self.tap(1031.,769.).await;
        let imported=self.lib.diff;
        let song=&self.db.songs[ly];
        assert_eq!(song.charts[imported].key_name(),"LY");
        assert_ne!(song.track(native),song.track(imported));
        self.tap(1505.,782.).await;self.wait_for_play().await;
        assert_eq!(self.stage.play.as_ref().unwrap().stats().total,615);
        self.complete_auto().await;
        let song=&self.db.songs[ly];
        self.cfg.record(song,imported,self.stage.results[0]);
        assert_eq!(self.cfg.best(song,imported).score,1_000_000);
        assert_eq!(self.cfg.best(song,native).score,0);
        log("PASS SP / DL / RPE / native and imported Legacy use independent audio and scores");
    }

    async fn check_phira(&mut self){
        let archive=std::path::PathBuf::from("D:/Charts/SP/Christmas.zip");
        if !archive.is_file(){return;}
        let root=std::path::PathBuf::from(format!("target/workshop-smoke-{}-{}",std::process::id(),get_time().to_bits()));
        self.go(Chapters);
        let chapter=self.db.phira();
        self.lib.chapter=chapter;
        self.lib.deck.reset(chapter,self.db.chapters.len());
        self.tap(941.,654.).await;
        self.expect(PhiraOnline);
        self.tap(455.,331.).await;
        let total=self.db.songs.len();
        self.smoke_source(root.clone(),archive);
        self.tap(1234.,749.).await;
        for _ in 0..400{
            self.inspect(1.2).await;
            if self.db.songs.len()>total{break;}
        }
        assert_eq!(self.db.songs.len(),total+1,"{:?}",self.toast);
        let reloaded=crate::phira::Depot::at(&root).songs();
        assert_eq!(reloaded.len(),1);
        assert_eq!(reloaded[0].charts[0].notes,177);
        self.tap(1234.,749.).await;
        self.finish_transition(Songs).await;
        assert_eq!(self.lib.chapter,chapter);assert_eq!(self.lib.song,total);
        self.tap(457.,48.).await;self.expect(PhiraOnline);
        self.tap(615.,56.).await;self.finish_transition(Songs).await;
        self.lib.auto=true;
        self.tap(1508.,779.).await;self.wait_for_play().await;
        self.complete_auto().await;
        self.tap(1541.,843.).await;self.finish_transition(Songs).await;
        self.tap(58.,55.).await;self.finish_transition(Chapters).await;
        assert_eq!(self.lib.chapter,chapter);
        self.audio.stop();
        for _ in 0..40 {
            if fs::remove_dir_all(&root).is_ok(){break;}
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        log("PASS Phira chapter / offline package install / reopen / online-local navigation / 177 notes / results");
    }
    async fn check_custom(&mut self){
        let mut files:Vec<_>=["D:/Charts/IN/000AinSophAur.Yumeji-IN.pez","D:/Charts/DL/Anomaly IN 修复版.zip","D:/Charts/SP/Christmas.zip"]
            .into_iter().map(std::path::PathBuf::from).filter(|p|p.is_file()).collect();
        if files.is_empty()||!files.last().unwrap().ends_with("Christmas.zip"){return;}
        let total=files.len();
        files.push(files.last().unwrap().clone());
        let root=scratch("opphilon-custom-");
        let depot=crate::phira::Depot::at(root.path());
        let local=self.db.local_song_count();
        let records=self.db.chapters[0].members.len();
        let index=self.db.custom();
        self.go(Chapters);
        self.lib.chapter=index;
        self.lib.deck.reset(index,self.db.chapters.len());
        self.inspect(1.).await;
        self.imports.start(depot.clone(),files);
        let start=std::time::Instant::now();
        while self.scene==Chapters{
            assert!(start.elapsed().as_secs()<25,"custom import timed out {:?}",self.toast);
            self.inspect(1.1).await;
        }
        self.finish_transition(Songs).await;
        assert_eq!(self.lib.list.len(),total);
        assert_eq!(self.db.chapters[0].members.len(),records);
        assert_eq!(self.db.local_song_count(),local);
        assert_eq!(self.lib.chapter,index);
        let s=&self.db.songs[self.lib.song];
        assert_eq!(s.title,"Christmas");
        assert_eq!(s.charts[0].format,"RPE");
        assert_eq!(s.charts[0].notes,177);
        assert_eq!(s.charts[0].source,"Custom");
        let reopened=depot.songs();
        assert_eq!(reopened.len(),total);
        assert!(reopened.iter().any(|song|song.key(0)==s.key(0)));
        self.lib.auto=true;
        self.tap(1508.,779.).await;self.wait_for_play().await;
        self.complete_auto().await;
        self.tap(1541.,843.).await;self.finish_transition(Songs).await;
        self.tap(58.,55.).await;self.finish_transition(Chapters).await;
        assert_eq!(self.lib.chapter,index);
        self.audio.stop();
        root.close().unwrap();
        log("PASS Custom / PEZ and ZIP / RPE metadata / duplicate handling / play / results / local score isolation");
    }

    async fn check_split(&mut self){
        let total=self.db.chapters.len();
        let base_only=self.db.chapters[0].members.is_empty();
        self.go(Chapters);
        self.lib.chapter=0;
        self.lib.deck.reset(0,total);
        self.inspect(1.1).await;
        if base_only{
            assert_eq!(self.db.songs.len(),1);
            self.tap(635.,642.).await;
            assert!(self.stage.tutorial&&self.stage.tutorial_from_deck);
            self.wait_for_play().await;
            self.stage.auto=true;self.complete_auto().await;
            self.tap(1542.,844.).await;self.finish_transition(Chapters).await;
        }else{
            for i in 1..total{
                let c=&self.db.chapters[i];
                if c.community()||c.missing(){continue;}
                self.select_chapter(i,false);
                self.finish_transition(Songs).await;
                assert!(self.lib.list.contains(&self.lib.song));
                self.go(Chapters);
            }
        }
        self.jump(10);
        self.inspect(0.45).await;
        self.tap(722.,55.).await;
        self.settle().await;
        self.tap(786.,856.).await;self.expect(FontsPage);
        self.tap(58.,55.).await;self.expect(Settings);
        self.tap(58.,55.).await;self.finish_transition(Chapters).await;
        self.open_phira();self.inspect(1.2).await;
        self.check_custom().await;
        log(&format!("PASS split install / base_only={base_only} / deck / chapters / settings / fonts / community"));
    }

    pub async fn check_ui(&mut self){
        assert!(self.temporary&&!self.gallery);
        if Path::new("assets/chapters.json").exists(){
            self.check_split().await;
            log("ALL UI CHECKS PASSED");return;
        }
        self.check_nav().await;
        self.check_interrupted_song_scroll().await;
        self.check_search().await;
        self.check_random_branches().await;
        self.check_picker().await;
        log("PASS file picker / folders / multi-selection / cancel / file kinds");
        self.check_settings().await;
        self.check_play().await;
        self.check_course().await;
        self.check_saturn().await;
        self.check_replay().await;
        self.check_imports().await;
        self.check_phira().await;
        self.check_custom().await;
        log("ALL UI CHECKS PASSED");
    }
}
