//! Build-index navigation and the chapter V–VII replay routes.
use super::*;
#[path = "events/title.rs"]
mod title;

fn story_only(id:u8)->bool{matches!(id,23|24|26..=33|35..=37)}
pub fn event_song(i:u8)->&'static str{match i{
    14=>"Spasmodic",15=>"Igallta",16=>"Chronostasis",17=>"Glaciaxion",_=>"Rrharil"
}}
const SCENES:&[(u8,&str)]=&[
    (0,"启动"),(1,"音频初始化"),(2,"标题  2.0"),(3,"标题  3.0"),(34,"标题  4.0"),
    (4,"场景切换"),(5,"加载"),(6,"章节选择"),(7,"歌曲选择"),(8,"课题模式"),
    (9,"课题结算"),(10,"设置"),(11,"音频调试"),(12,"游玩"),(13,"成绩结算"),
    (14,"Spasmodic"),(15,"Igallta"),(18,"时间倒流"),(16,"Chronostasis"),(17,"Glaciaxion"),
    (19,"时钟之路"),(20,"Rrhar'il"),(21,"制作组"),(22,"Saturn OS"),(25,"黑场"),
    (23,"第八章"),(24,"321 解锁"),(26,"QD 事件"),(27,"Distorted Fate"),(28,"第九章"),
    (29,"伪课题"),(30,"第九章 二相"),(31,"二相转场"),(32,"Desultory 解锁"),(33,"Desultory 前导"),
    (35,"解谜"),(36,"演绎"),(37,"终演"),
    (40,"暂停"),(41,"重演"),(42,"教学"),(43,"曲绘"),(44,"课题选曲"),
];

impl App{
    pub fn splash(&mut self,n:u8){
        let t=self.page_time;
        let (x,y)=if n==4{
            bg("SS4Blur",0.07);
            let art_x=-456.+(t*0.18).sin()*6.;
            image("BG #29092",art_x,0.,2076.,900.,WHITE);
            // The illustration fades out to the right of the platform.
            horizontal_fade(835.,0.,380.,900.,a(INK,0.),a(INK,0.90));
            horizontal_fade(1215.,0.,385.,900.,a(INK,0.90),a(INK,0.96));
            TriGrid::Splash.draw(self.grid_time(),0.48);
            for i in 0..68{
                let p=i as f32;
                let xx=1598.-(p*91.+t*(17.+(p*0.47).sin()*7.)).rem_euclid(534.);
                let yy=(p*53.7+14.*(t+p).sin()).rem_euclid(900.);
                let r=1.+(p*3.74).sin().abs()*4.;
                draw_poly(xx,yy,4,r,p*16.+t*14.,a(WHITE,(0.05+0.16*(t*1.3+p).sin()).max(0.)));
            }
            (1270.,429.)
        }else{
            title::draw(n,t,if self.temporary{162}else{self.entered.to_bits().rotate_right(20)})
        };
        let width=if n==4{416.}else{500./1.2}+28.*(1.-ease(t*1.8));
        icon("Phigros",x,y,width,WHITE);
        center("点击屏幕开始",x,if n==4{528.}else{y+(171.+46.1)/1.2},28.,a(WHITE,0.73+0.27*(t*2.4).sin()));
        if n==4{right("Version  4.1.0",1460.,347.,20.,a(WHITE,0.94));}
        else {right("Version  4.1.0",bounds().right()-20.,bottom()-29.,19.,WHITE);}
        if escape(){self.quit=true;}
        else if hit(){self.sound("Tap1");self.loading_to=Chapters;self.go(Turn);}
    }
    pub fn init_event(&mut self,i:u8){
        match i{
            14=>self.audio.bgm("FakeAboutUs0"),
            15=>{self.video=Some(Video::open("assets/video/Iga_Loop.mp4"));self.audio.bgm("IgalltaUnlock0");}
            16|17=>{
                let song=&self.db.songs[self.db.find(event_song(i))];
                let _=self.audio.start(&song.audio,true,Some((song.preview_start,song.preview_end)));
            }
            19|20=>self.audio.bgm("Clock"),
            _=>{}
        }
    }
    pub fn movie_start(&mut self,id:u8){
        let source=match id{
            14=>"Spas_Unlock",15=>"Iga_Main",18=>"TimeReverse_Video",20=>"Rrharil_Unlock",
            24=>"321_Unlock_Final_Plus",26=>"QD",31=>"ToPhase2",_=>"Rrharil_Unlock",
        };
        let path=format!("assets/video/{source}.mp4");
        self.video=Some(Video::open(&path));
        if let Err(e)=self.audio.start(&path,false,None){self.notice(e);}
    }
    pub fn movie(&mut self,index:u8){
        let t=self.page_time;
        let done=match self.video.as_mut().map(|v|v.draw(t)){
            Some(Ok(done))=>done,
            Some(Err(e))=>{self.notice(e);true}
            None=>true,
        };
        if is_key_down(KeyCode::Space)||is_mouse_button_down(MouseButton::Left){
            self.hold+=get_frame_time();
            let b=bounds();
            draw_rectangle(b.x,b.bottom()-6.,b.w*self.hold.min(1.),6.,WHITE);
        }else{self.hold=0.;}
        if index==26 {
            quad(60.,790.,1480.,60.,0.,a(BLACK,0.0));
            center("第三章 · 幽蓝边界",800.,868.,22.,a(WHITE,0.55));
        }
        if escape(){
            match index { 24=>self.enter_ch8(), 26|31=>self.enter_ch9(0), _=>self.end_replay() }
        } else if done||self.hold>1.||key(KeyCode::Enter){
            match index {
                18=>self.go(Event(16)),
                24=>self.enter_ch8(),
                26=>self.enter_ch9(0),
                31=>self.enter_ch9(1),
                _=>self.play_event(index),
            }
        }
    }
    pub fn event(&mut self,id:u8){
        if escape(){self.end_replay();return;}
        let t=self.page_time;
        match id{
            14=>{
                bg("BG",0.45);
                let disp=(t*4.).sin().powi(37)*8.;
                for i in 0..16{
                    let p=i as f32;
                    let yy=930.-(t*51.-p*92.+800.).rem_euclid(16.*92.);
                    if !(-20.0..920.).contains(&yy){continue;}
                    let line=self.db.credits[0].lines().filter(|v|v.len()>3).nth(i).unwrap_or("");
                    middle(line,800.+disp,yy,27.,1100.,a(WHITE,0.65));
                }
                quad(447.,505.,704.,108.,29.,a(BLACK,0.87));
                center("点击屏幕开始",800.-disp,559.,32.,WHITE);
                if hit(){self.go(Movie(id));}
            }
            15=>{
                match self.video.as_mut().map(|v|v.draw(t)){
                    Some(Ok(true))=>{
                        self.video=Some(Video::open("assets/video/Iga_Loop.mp4"));self.entered=get_time();
                    }
                    Some(Err(e))=>{self.video=None;self.notice(e);}
                    _=>{}
                }
                if self.video.is_none(){
                    bg(&self.db.songs[self.db.find("Igallta")].cover,0.4);
                    center("点击屏幕开始",800.,694.,32.,WHITE);
                }
                if hit(){self.go(Movie(id));}
            }
            16|17=>{
                let s=&self.db.songs[self.db.find(event_song(id))];
                let d=s.diff(&self.db.songs[self.lib.song].charts[self.lib.diff].difficulty);
                if id==16{
                    bg("ChronostasisBlur",0.26);
                    image("Chronostasis",194.,120.,1212.,640.,WHITE);
                    icon("Button_Left",79.,61.,159.,WHITE);icon("Button_Right",1521.,61.,159.,WHITE);
                    icon("back",53.,51.,44.,WHITE);icon("setting",1547.,51.,42.,WHITE);
                    quad(-50.,138.,1110.,173.,50.,a(WHITE,0.91));
                    label(&s.title,84.,194.,66.,INK);label(&s.composer,84.,265.,28.,INK);
                    quad(-45.,691.,727.,151.,42.,a(WHITE,0.91));
                    let b=self.cfg.best(s,d);
                    num(&format!("{:07}",b.score),115.,745.,62.,INK);
                    label(&format!("{:.2}%",b.accuracy*100.),119.,803.,25.,INK);
                    center(&s.charts[d].name(),514.,761.,32.,INK);
                    icon("play",1476.,773.,248.,WHITE);
                    if clicked(0.,0.,156.,121.){self.end_replay();return;}
                    if clicked(1438.,0.,162.,121.){self.open_settings(0);return;}
                    if clicked(394.,689.,281.,152.){
                        let next=(d+1)%s.charts.len();let name=&s.charts[next].difficulty;
                        self.lib.diff=self.db.songs[self.lib.song].diff(name);return;
                    }
                    if clicked(1353.,676.,247.,195.)||key(KeyCode::Enter)||key(KeyCode::Space){self.play_event(id);}
                }else{
                    bg(&s.cover,0.14);
                    icon("Back #21625",417.,62.,260.,WHITE);icon("Setting #21627",1353.,62.,260.,WHITE);
                    icon("songsNameBar",671.,278.,740.,WHITE);
                    center("Glaciaxion",643.,230.,66.,WHITE);
                    center("SunsetRay",632.,328.,38.,WHITE);
                    icon("ScoreBar",512.,790.,741.,WHITE);icon("play",1476.,773.,248.,WHITE);
                    let b=self.cfg.best(s,d);
                    center(if b.total>0{grade(b)}else{"–"},253.,783.,58.,WHITE);
                    num(&format!("{:07}",b.score),362.,744.,53.,WHITE);
                    label(&format!("{:.2}%",b.accuracy*100.),363.,826.,31.,WHITE);
                    right(&s.charts[d].name(),784.,826.,29.,WHITE);
                    if clicked(277.,0.,262.,110.){self.end_replay();return;}
                    if clicked(1220.,0.,270.,110.){self.open_settings(0);return;}
                    if hit(){self.play_event(id);}
                }
            }
            18=>self.go(Movie(18)),
            19=>{
                bg("BG",0.65);
                let rings=["外环","中环","内环"].map(texture);
                for n in 0..15 {
                    let depth=(n as f32+(t*1.4).fract())/15.;
                    let r=110.*13f32.powf(depth);
                    let axis=Vec2::from_angle(t*0.4+depth*3.);
                    let p=vec2(800.,450.)+axis*r*0.08;
                    let alpha=(0.13+0.57*depth)*((1.-depth)*9.).min(1.);
                    for (j,tex) in rings.iter().enumerate(){
                        let side=2.*r*[1.,0.91,0.80][j];
                        draw_texture_ex(tex,p.x-side/2.,p.y-side/2.,a(WHITE,alpha),DrawTextureParams{
                            dest_size:Some(vec2(side,side)),rotation:t*[0.15,-0.24,0.41][j]+depth*3.,..Default::default()
                        });
                    }
                }
                for j in 0..12{
                    let a=j as f32*std::f32::consts::PI/6.-t*0.3;
                    let p=vec2(800.,450.)+Vec2::from_angle(a)*293.;
                    icon(["Tap2","Hold_Head","Drag (1)"][j%3],p.x,p.y,105.,WHITE);
                }
                quad(640.,397.,320.,106.,26.,a(BLACK,0.85));
                center("Rrhar'il",800.,450.,56.,WHITE);
                if hit(){self.go(Event(20));}
            }
            _=>{
                bg("BG",0.5);
                for (j,name) in ["外环","中环","内环"].iter().enumerate(){
                    let tex=texture(name);
                    let w=[759.,618.,486.][j];
                    draw_texture_ex(&tex,800.-w/2.,450.-w/2.,WHITE,DrawTextureParams{
                        dest_size:Some(vec2(w,w)),rotation:t*[0.12,-0.24,0.44][j],..Default::default()
                    });
                }
                for (j,name) in ["时","分","秒"].iter().enumerate(){
                    let tex=texture(name);let w=[12.,19.,6.][j];let h=[120.,206.,335.][j];
                    draw_texture_ex(&tex,800.-w/2.,450.-h*0.96,WHITE,DrawTextureParams{
                        dest_size:Some(vec2(w,h)),pivot:Some(vec2(800.,450.)),rotation:-[0.2,0.6,1.7][j]*t+2.*j as f32,..Default::default()
                    });
                }
                quad(640.,676.,320.,52.,14.,a(BLACK,0.82));
                center("点击屏幕开始",800.,702.,30.,a(WHITE,0.8+0.2*t.sin()));
                if hit(){self.go(Movie(20));}
            }
        }
    }

    fn end_replay(&mut self){
        if self.event_return==Songs{self.load_page(Songs);}else{self.go(Replay);}
    }
    // A chapter VII replay crosses three separately installable collections.
    // Check the remaining route before entering it, including direct jumps.
    fn missing_replay_song(&self,id:u8)->Option<&'static str>{
        let parts:&[u8]=match id {
            18|16=>&[16,17,20],17=>&[17,20],_=>std::slice::from_ref(&id),
        };
        parts.iter().map(|&i|event_song(i)).find(|name|self.db.song_index(name).is_none())
    }
    pub(super) fn start_replay(&mut self,id:u8){
        if let Some(name)=self.missing_replay_song(id){
            self.notice(format!("重演需要 {name}，请先安装对应的章节包。"));
            return;
        }
        self.go(if id==18{Movie(id)}else{Event(id)});
    }
    pub fn replay(&mut self){
        bg("MainStory7Blur",0.6); TriGrid::Special.draw(self.grid_time(),0.48);
        fit("重演",191.,65.,42.,600.,WHITE);
        right("VISION REPLAY",1497.,70.,28.,a(WHITE,0.75));
        center("重演中的成绩不会写入游玩记录",800.,149.,26.,WHITE);
        for (n,(id,song)) in [(14,"第五章"),(15,"第六章"),(18,"第七章")].iter().enumerate(){
            let x=159.+440.*n as f32;
            let img=self.db.song_index(event_song(*id)).map(|i|&self.db.songs[i]);
            if let Some(s)=img{cover(&s.cover,x,214.,414.,484.,130.,WHITE);}
            else{quad(x,214.,414.,484.,130.,a(BLACK,0.65));}
            gradient(x-39.,410.,414.,288.,77.,a(BLACK,0.),a(BLACK,0.85));
            fit(song,x+10.,586.,25.,345.,WHITE);
            let name=img.map_or("未安装",|s|s.title.as_str());
            title(name,x,643.,48.,380.,WHITE);
            if hover(x,214.,414.,484.){quad(x,214.,414.,484.,130.,a(WHITE,0.15));}
            if clicked(x,214.,414.,484.){self.start_replay(*id);return;}
        }
        if button("自动演奏",127.,761.,208.,66.,self.lib.auto){self.lib.auto=!self.lib.auto;}
        for (n,(id,song)) in [(16,"Chronostasis"),(17,"Glaciaxion"),(19,"时钟之路"),(20,"Rrhar'il")].iter().enumerate(){
            if button(song,378.+278.*n as f32,761.,263.,66.,false){self.start_replay(*id);return;}
        }
        if back(){self.go(Saturn);}
    }
    pub fn menu(&mut self){
        bg("MainStoryLegacyBlur",0.7);grid(self.page_time,0.06);
        title("场景预览",190.,61.,45.,520.,WHITE);
        right("OpPhilon     /     4.1.0     162",1494.,63.,23.,a(WHITE,0.72));
        let show=self.story_tools;
        for (j,&(id,name)) in SCENES.iter().filter(|&&(i,_)|show||!story_only(i)).enumerate(){
            let cols=if show{6}else{5};
            let x=if show{84.+(j%cols) as f32*243.}else{162.+(j%cols) as f32*272.-(j/cols) as f32*18.};
            let y=if show{112.+(j/cols) as f32*86.}else{150.+(j/cols) as f32*111.};
            let p=Plate::new(x,y,if show{229.}else{257.},if show{74.}else{94.});
            let on=p.hover();
            p.fill(if on{WHITE}else{a(INK,0.88)});
            let col=if on{INK}else{WHITE};
            label(&format!("{id:02}"),x+20.,y+26.,16.,if on{INK}else{CYAN_LIGHT});
            fit(name,x+54.,p.cy(),23.,p.w-71.,col);
            if p.clicked(){self.jump(id);return;}
        }
        center("F1   场景预览        F11   全屏        F12   截图        Esc   返回",800.,884.,21.,WHITE);
        if back(){self.go(Chapters);}
    }
    fn demo_charts(&self)->Option<[(usize,usize);3]>{
        let all=&self.db.chapters[0].members;
        if all.is_empty(){return None;}
        let start=self.db.song_index("Glaciaxion")
            .and_then(|id|all.iter().position(|&i|i==id)).unwrap_or(0);
        Some(std::array::from_fn(|n|{
            let id=all[(start+n)%all.len()];
            (id,self.db.songs[id].diff(["IN","HD","IN"][n]))
        }))
    }
    fn demo_play(&mut self,index:u8){
        let Some(charts)=self.demo_charts()else{return;};
        let (id,diff)=charts[0];
        let course=index==9||index==8;
        self.select_chapter(0,course);
        self.lib.song=id;self.lib.diff=diff;
        self.lib.picks=charts.to_vec();
        self.stage=Stage{auto:true,current:(id,diff),..Default::default()};
        if course{self.stage.course=self.lib.picks.clone();}
        for &(i,d) in if course {self.lib.picks.as_slice()}else{&self.lib.picks[..1]} {
            let chart=&self.db.songs[i].charts[d];
            let Ok(mut p)=Play::load_file(&chart.path,0.,false) else{self.notice("预览谱面不可用");return;};
            p.set_chart_aspect(chart.aspect_ratio,chart.force_aspect_ratio);
            let full=index==9||index==13;
            self.stage.length=p.end_time();
            self.stage.time=if full {p.end_time()}else if self.gallery{30.5}else{0.};
            p.update(self.stage.time,true);
            if full {self.stage.results.push(p.stats());}
            self.stage.chart_fx=Some(crate::play::effects::ChartFxRenderer::new(p.chart_effects()));
            self.stage.play=Some(p);
        }
        self.go(match index {8=>CourseStart,9=>CourseEnd,12=>Game,13=>Results,_=>Pause});
        if index==40&&!self.gallery {
            let _=self.audio.start(&self.db.songs[id].audio,false,None);
            self.audio.pause(true);
        }
    }
    pub fn jump(&mut self,id:u8){
        self.toast=None;
        self.event_return=Replay;
        if story_only(id)&&!self.story_tools{self.go(Menu);return;}
        let available=self.db.chapters[0].members.len();
        if (matches!(id,7|12|13|40) && available==0) || (matches!(id,8|9|44) && available<3){
            if self.scene!=Menu{self.go(Chapters);}
            self.notice("此预览需要已安装的章节谱面。");
            return;
        }
        self.return_to=Chapters;
        match id {
            0=>self.go(Boot),1=>self.go(Dsp),2|3=>self.go(Splash(id)),34=>self.go(Splash(4)),
            4=>{self.loading_to=Chapters;self.go(Turn)},5=>{self.loading_to=Chapters;self.go(Loading)},6=>self.go(Chapters),
            7|44=>{
                if self.gallery && let Some(picks)=self.demo_charts(){(self.lib.song,self.lib.diff)=picks[0];}
                self.select_chapter(0,id==44);
            }
            8 if !self.gallery=>{
                if let Some(mut charts)=self.demo_charts(){
                    self.select_chapter(0,true);
                    charts[0].1=self.db.songs[charts[0].0].diff("EZ");
                    self.lib.picks=charts.to_vec();self.begin_selection();
                }
            }
            12 if !self.gallery=>{self.select_chapter(0,false);self.begin_selection();}
            8|9|12|13|40=>self.demo_play(id),
            10=>{self.settings=Settings{filter:self.lib.diff.min(3),..Default::default()};self.go(Settings);}
            11=>{self.settings=Settings{tab:2,..Default::default()};self.go(Fix);}
            14..=20=>self.start_replay(id),
            23=>self.enter_ch8(),
            24=>self.go(Movie(24)),
            26=>self.go(Movie(26)),
            27=>self.enter_df(),
            28=>self.enter_ch9(0),30=>self.enter_ch9(1),29=>{self.caps.fake_sel=0;self.caps.fake_diff=2;self.go(Ch9Fake);},
            31=>self.go(Movie(31)),
            32=>self.go(Event(32)),
            33=>{self.caps.vstage=0;self.go(DsIntro);self.ds_open("ds unlockIntro_Sound",0);},
            35=>{self.caps.puzzle_done=false;self.caps.puzzle_popup=false;let f=caps::Caps::default();self.caps.pieces=f.pieces;self.go(Puzzle);},
            36=>self.enter_deduct(),
            37=>self.enter_deduct_end(),
            21=>self.go(Credits),
            22=>{self.saturn=Default::default();self.go(Saturn);}
            25=>self.go(Black),41=>self.go(Replay),42=>self.tutorial(),
            43=>{self.saturn.show_covers();self.go(Saturn);}
            _=>self.go(Menu),
        }
    }
    async fn snap(&mut self,name:&str,time:f32){
        self.page_time=time;
        clear_background(BLACK);begin_pointer(motion::idle_position(),false,false,false);self.draw();next_frame().await;
        clear_background(BLACK);begin_pointer(motion::idle_position(),false,false,false);self.draw();
        screenshot(name);next_frame().await;
    }
    pub async fn gallery(&mut self){
        let partial=self.db.chapters.iter().any(|c|c.missing());
        for &(i,_) in SCENES{
            if story_only(i)&&(!self.story_tools||partial){continue;}
            if matches!(i,14..=20)&&self.missing_replay_song(i).is_some(){continue;}
            self.jump(i);
            let sample=match i{0=>0.85,1=>0.4,4=>0.12,5=>0.8,8|42=>1.,15=>2.4,18=>0.65,25=>0.3,37=>4.0,23|28|29|30|35=>1.7,_=>1.7};
            let video_scene=matches!(i,18|15|24|26|27|31|33|37);
            if video_scene{
                let target=sample;
                let start=std::time::Instant::now();
                let limit=if i==37 {20.} else {8.};
                while start.elapsed().as_secs_f32()<limit {
                    clear_background(BLACK);begin();
                    self.page_time=target;
                    if let Some(v)=&mut self.video{
                        if let Err(e)=v.draw(target){eprintln!("{e}");break;}
                        if v.caught_up(){break;}
                    }
                    next_frame().await;
                }
            }
            self.snap(&format!("{i:02}"),if i==10 {0.63}else{sample}).await;
        }
        self.jump(6);
        self.snap("chapter-glow",0.44).await;
        for (key,label) in [("ExtraSP","sp"),("ExtraDL","dl"),("Phira","phira"),(data::CUSTOM,"custom"),("Single","single"),("MainStoryLegacy","legacy")]{
            if let Some(i)=self.db.chapters.iter().position(|ch|ch.image==key){
                self.go(Chapters);
                self.lib.chapter=i;self.lib.deck.reset(i,self.db.chapters.len());
                self.snap(&format!("chapter-{label}"),1.2).await;
                if key.starts_with("Extra")&&!self.db.chapters[i].missing(){
                    self.select_chapter(i,false);
                    self.snap(&format!("songs-{label}"),1.2).await;
                }
                if key=="Phira"{
                    self.open_phira();
                    self.snap("phira-online",1.2).await;
                }
            }
        }
        // Remaining snapshots are authored for the complete development library.
        if partial{return;}
        let ly=self.db.find("ENERGYSYNERGYMATRIX");
        if self.db.songs[ly].charts.iter().any(|c|c.source=="LY"){
            self.lib.song=ly;self.lib.diff=self.db.songs[ly].diff("LY");
            self.select_chapter(0,false);self.snap("song-ly",1.3).await;
        }
        self.jump(44);
        let i=self.db.find("Glaciaxion");
        self.lib.picks=vec![(i,2),(i,1),(i,0)];
        self.snap("course-selected",1.6).await;
        self.jump(7);self.snap("song-glow",0.44).await;
        self.cfg.mirror=true;self.snap("song-mirror",1.8).await;
        self.cfg.mirror=false;
        self.jump(22);
        self.saturn.folder=Some(1);self.snap("saturn-file",1.6).await;
        self.jump(22);self.saturn.confirm=true;self.snap("saturn-replay",1.6).await;
        if self.story_tools {
        self.jump(6);
        let c8=self.db.chapters.iter().position(|c|c.image=="MainStory8_2").unwrap_or(0);
        self.lib.chapter=c8; self.snap("chapters-8",1.2).await;
        let c9=self.db.chapters.iter().position(|c|c.image=="MainStory9").unwrap_or(0);
        self.lib.chapter=c9; self.snap("chapters-9",1.2).await;
        self.jump(23); self.caps.ch8_sel=4; self.caps.ch8_diff=2; self.caps.ch8_detail=true;
        self.snap("ch8-detail",1.6).await;
        self.jump(28); let si=self.db.find("Evanescent"); self.caps.ch9_sel=Some(si); self.caps.ch9_diff=2;
        self.snap("ch9-detail",1.6).await;
        self.jump(35); self.caps.puzzle_done=true; self.snap("puzzle-done",1.6).await;
        self.caps.puzzle_popup=true; self.snap("puzzle-popup",1.6).await;
        }
        for (name,s) in [("menu",Menu),("saturn-boot",SaturnBoot),("settings-profile",Settings),("settings-others",Settings)]{
            self.go(s);self.page_time=1.1;
            if s==Settings {self.settings=Settings{tab:if name.ends_with("profile"){1}else{2},filter:2,..Default::default()};}
            self.snap(name,1.1).await;
        }
        self.jump(10);
        self.snap("hit-start",1.075).await;
        self.snap("hit-mid",1.255).await;
        self.snap("hit-fade",1.345).await;
        self.settings.sub=8;
        self.snap("settings-local",1.04).await;
        self.settings.sub=0;
        self.settings.options.teleport(929.);
        self.snap("settings-scroll",0.68).await;
        self.settings=Settings{tab:1,filter:2,editing:Some(self.cfg.clone()),..Default::default()};
        self.snap("settings-edit",1.).await;
        // Extra beat boards that are otherwise skipped by the numeric scene
        // gallery: the footer loader and the chart-introduction page.
        self.jump(5); self.snap("page-loading",0.8).await;
        let id=self.db.find("Glaciaxion"); let diff=self.db.songs[id].diff("IN");
        self.stage=Stage{auto:true,current:(id,diff),..Default::default()};
        self.go(Ready); self.snap("page-ready",1.8).await;

        // Hand-off wipe from the song list to the chart-introduction page.
        self.jump(7);
        clear_background(BLACK);begin_pointer(motion::idle_position(),false,false,false);
        self.page_time=1.8;self.draw();
        self.begin_selection();
        next_frame().await;
        for (name,t) in [("page-wipe-1",0.10),("page-wipe-2",0.18),("page-wipe-3",0.30)]{
            self.snap(name,t).await;
        }
        if let Some(i)=self.db.songs.iter().position(|s|s.id=="SP.Christmas.0"){
            let mut play=Play::load_file(&self.db.songs[i].charts[0].path,0.,false).unwrap();
            let chart=&self.db.songs[i].charts[0];
            play.set_chart_aspect(chart.aspect_ratio,chart.force_aspect_ratio);
            let chart_fx=Some(crate::play::effects::ChartFxRenderer::new(play.chart_effects()));
            self.stage=Stage{auto:true,current:(i,0),length:play.end_time(),play:Some(play),chart_fx,..Default::default()};
            self.go(Game);
            // Christmas has a -25 ms chart offset on the audio clock.
            for (label,t) in [("christmas-approach",9.24),("christmas-close",9.49),
                ("christmas-start",9.69),("christmas-notes",27.08),("christmas-hold",31.54),("christmas-end",62.08)]{
                self.stage.time=t-0.025;
                self.snap(label,t).await;
            }
        }
    }
}

