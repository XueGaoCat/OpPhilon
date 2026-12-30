//! Song lists, navigation and audition state. Geometry lives in selector.rs.
use super::*;
use motion::{Axis,Deck,Scroll,LIST_STEP};
#[path = "library/selector.rs"]
mod selector;
#[path = "library/random.rs"]
mod random;
pub use selector::{rank,draw_selection,draw_art,cover_panel};
pub(super) use selector::{ACTIVE_Y,INFO,TOOLBAR,DifficultyStrip,draw_selection_label,labelled_arrow};
pub(super) use random::letter_at;

#[derive(Default)]
pub struct Library{
    pub chapter:usize, pub song:usize,pub diff:usize,
    pub challenge:bool,pub picks:Vec<(usize,usize)>,pub auto:bool,
    pub last_move:f64,pub preview:Option<(usize,usize)>,pub detail:bool,
    pub deck:Deck,pub counts:Vec<[usize;4]>,
    pub order:usize,pub reverse:bool,
    pub(super) search:search::Search,
    pub(super) list:Vec<usize>,scroll:Scroll,tracking:Option<Axis>,
    destination:Option<usize>,badge:Scroll, previous_diff:Option<usize>,
    diff_count:Scroll,
    shuffle:Option<random::Travel>,
    random_hold:Option<(f32,bool)>,
}
pub(crate) const STANDARD:[&str;4]=["EZ","HD","IN","AT"];
pub(crate) fn standard(d:&str)->bool{STANDARD.contains(&d)}

fn matches_song(song:&data::Song,terms:&[&str])->bool{
    let mut fields=vec![song.title.as_str(),&song.composer,&song.id,&song.illustrator,&song.chapter_label];
    for chart in &song.charts{
        fields.extend([chart.charter.as_str(),&chart.difficulty,chart.short_name(),chart.key_name()]);
    }
    let text=fields.join(" ").to_lowercase();
    terms.iter().all(|term|text.contains(term))
}
pub fn counts(db:&Data,cfg:&Profile,ids:&[usize],diff:Option<&str>)->[usize;4]{
    let mut count=[0;4];
    for &i in ids{
        let s=&db.songs[i];
        let mut best=None::<Stats>;
        for (d,c) in s.charts.iter().enumerate(){
            if (!standard(&c.difficulty)&&!matches!(s.chapter.as_str(),"ExtraSP"|"Phira"|data::CUSTOM))||diff.is_some_and(|v|c.difficulty!=v){continue;}
            let record=if cfg.records.is_empty(){Stats::default()}else{cfg.best(s,d)};
            if best.is_none_or(|b|record.score>b.score){best=Some(record);}
        }
        if let Some(b)=best{
            count[0]+=1;
            count[1]+=usize::from(b.score>=700_000);
            count[2]+=usize::from(b.total>0&&b.max_combo==b.total);
            count[3]+=usize::from(b.score==1_000_000);
        }
    }
    count
}
impl Library{
    pub fn new(db:&Data,cfg:&Profile)->Self{
        let song=cfg.last_song;
        let diff=db.songs[song].diff(&cfg.difficulty);
        let mut lib=Self{chapter:cfg.chapter,song,diff,order:cfg.order.min(3),reverse:cfg.reverse,..Default::default()};
        lib.refresh_stats(db,cfg);
        lib.deck.reset(lib.chapter,db.chapters.len());
        lib.diff_count.teleport(Self::standard_charts(db,lib.song) as f32);
        lib
    }
    fn standard_charts(db:&Data,song:usize)->usize{
        let n=db.songs[song].charts.iter().filter(|c|standard(&c.difficulty)).count();
        if n==0{1}else{n}
    }
    pub fn refresh_stats(&mut self,db:&Data,cfg:&Profile){
        let difficulty=&db.songs[self.song].charts[self.diff].difficulty;
        let level=if standard(difficulty){difficulty.as_str()}else{"IN"};
        self.counts=db.chapters.iter().enumerate().map(|(i,ch)|
            counts(db,cfg,&ch.members,(i==0).then_some(level))).collect();
    }
    pub fn sort(&mut self,db:&Data,cfg:&Profile){
        self.list=db.chapters[self.chapter].members.clone();
        let query=self.search.text.to_lowercase();
        let terms=query.split_whitespace().collect::<Vec<_>>();
        if !terms.is_empty(){self.list.retain(|&i|matches_song(&db.songs[i],&terms));}
        if self.list.is_empty(){self.settle(db);return;}
        let community=db.chapters[self.chapter].community();
        let difficulty=&db.songs[self.song].charts[self.diff].difficulty;
        if self.order!=0{
            // Stable sort: equal constants or scores use the same title order.
            self.list.sort_by_cached_key(|&i|db.songs[i].title.to_lowercase());
        }
        match self.order {
            2=>self.list.sort_by_key(|&i|{
                db.songs[i].charts.iter().find(|c|community||&c.difficulty==difficulty)
                    .map_or(i32::MAX,|c|(c.level*10.).round() as i32)
            }),
            3=>self.list.sort_by_key(|&i|{
                let s=&db.songs[i];
                s.charts.iter().position(|c|community||&c.difficulty==difficulty)
                    .map_or(u32::MAX,|d|cfg.best(s,d).score)
            }),
            _=>{}
        }
        if self.reverse {self.list.reverse();}
        if !self.list.contains(&self.song){self.change(db,self.list[0]);}
        self.settle(db);
    }
    pub(super) fn settle(&mut self,db:&Data){
        self.shuffle=None;
        self.random_hold=None;
        self.scroll.teleport(self.cursor() as f32*LIST_STEP);
        self.destination=None;self.tracking=None;
        self.badge.teleport(self.diff as f32);
        self.previous_diff=None;
        self.diff_count.to_after(Self::standard_charts(db,self.song) as f32,0.,11.);
    }
    fn change(&mut self,db:&Data,song:usize){
        if self.song==song{return;}
        self.diff=db.songs[song].diff(db.songs[self.song].charts[self.diff].key_name());
        self.song=song;
        self.badge.teleport(self.diff as f32);
        self.previous_diff=None;
        // The difficulty strip grows or shrinks smoothly when the next song
        // has a different number of standard charts.
        self.diff_count.to_after(Self::standard_charts(db,song) as f32,0.,11.);
        self.last_move=get_time();
        self.detail=false;
    }
    fn cursor(&self)->usize{self.list.iter().position(|&i|self.song==i).unwrap_or(0)}
    pub(super) fn centered(&self)->bool{
        self.shuffle.is_none()&&self.tracking.is_none()&&!self.scroll.moving()&&self.destination.is_none()
            &&(self.scroll.pos-self.cursor() as f32*LIST_STEP).abs()<0.01
    }
    fn max_pos(&self)->f32{self.list.len().saturating_sub(1) as f32*LIST_STEP}
    fn select(&mut self,db:&Data,index:usize){
        if self.list.is_empty(){return;}
        if self.shuffle.is_some(){self.settle(db);}
        let index=index.min(self.list.len()-1);
        self.change(db,self.list[index]);
        self.tracking=None;
        let target=index as f32*LIST_STEP;
        if (target-self.scroll.pos).abs()>8.*LIST_STEP {self.scroll.teleport(target);}
        self.scroll.to(target);self.destination=Some(index);
    }
    fn advance(&mut self,db:&Data,n:i32){
        if n==0||self.list.is_empty(){return;}
        let index=(self.cursor() as i32+n).clamp(0,self.list.len() as i32-1);
        self.select(db,index as usize);
    }
    fn update_drag(&mut self,db:&Data,dt:f32){
        let limit=self.max_pos();
        if self.shuffle.is_some(){
            if pressed()||mouse_wheel().1!=0.{self.settle(db);}
            else{
                self.tick_shuffle(db,dt);
                self.diff_count.tick(dt);
                return;
            }
        }
        if pressed(){
            // A second touch (e.g. Settings) can replace the captured finger
            // before its release. Never orphan a Scroll in tracking mode.
            let axis=if self.detail{None}else{Axis::from_point(pointer_start())};
            if self.scroll.tracking||axis.is_none()&&self.scroll.moving(){self.settle(db);}
            self.tracking=axis;
            if self.tracking.is_some(){self.scroll.start();self.destination=None;}
        }
        if let Some(axis)=self.tracking {
            if down()||drag().y!=0.{self.scroll.drag(-drag().y*axis.scale(),dt,limit);}
            if released()||!down(){
                self.scroll.release(limit,0.40,LIST_STEP);
                self.tracking=None;
            }
        }
        self.scroll.tick(dt);
        self.badge.tick(dt);
        self.diff_count.tick(dt);
        if self.destination.is_none(){
            let i=(self.scroll.pos.clamp(0.,limit)/LIST_STEP).round() as usize;
            self.change(db,self.list[i]);
        }
        if !self.scroll.moving(){self.destination=None;}
    }
    fn add(&mut self)->bool{
        let chart=(self.song,self.diff);
        if self.picks.len()>=3||self.picks.contains(&chart){return false;}
        self.picks.push(chart);true
    }
}

impl App{
    pub(super) fn room_random(&mut self,button:Plate)->bool{self.random_control(button)}
    pub fn select_chapter(&mut self,index:usize,course:bool) {
        let chapter=&self.db.chapters[index];
        if chapter.members.is_empty(){
            match chapter.image.as_str(){
                "Phira"=>self.open_phira(),
                data::CUSTOM=>self.pick_charts(),
                _=>self.choose_packs(),
            }
            return;
        }
        if course && chapter.members.len()<3{self.notice("课题模式需要至少三首曲目，请先安装章节包。");return;}
        self.lib.challenge=course;self.lib.picks.clear();
        self.lib.search.clear();
        self.lib.chapter=index;
        self.lib.sort(&self.db,&self.cfg);
        if self.multi.active(){self.go(Songs);return;}
        if self.story_tools&&!course {
            match self.db.chapters[index].image.as_str() {
                "MainStory8_2" => { self.enter_ch8(); return; }
                "MainStory9" => { self.enter_ch9(0); return; }
                _=>{}
            }
        }
        self.load_page(Songs);
    }
    pub fn play_downloaded(&mut self,id:usize){
        self.lib.change(&self.db,id);
        self.select_chapter(self.db.phira(),false);
    }
    pub(super) fn select_custom(&mut self,id:usize){
        self.lib.change(&self.db,id);
        let index=self.db.custom();
        self.lib.deck.reset(index,self.db.chapters.len());
        self.select_chapter(index,false);
    }
    pub fn select_song(&mut self,id:usize){
        self.lib.change(&self.db,id);
        self.select_chapter(0,false);
    }
    fn preview(&mut self){
        let (id,d)=(self.lib.song,self.lib.diff);
        if self.lib.preview!=Some((id,d)) && get_time()-self.lib.last_move>0.16 && !self.lib.scroll.tracking && self.lib.shuffle.is_none() {
            let s=&self.db.songs[id];
            let previous=self.lib.preview;
            self.lib.preview=Some((id,d));
            if let Some((old,k))=previous && old==id&&s.track(k)==s.track(d){return;}
            let range=if s.charts[d].source=="LY"{(0.,20.)}else{(s.preview_start,s.preview_end)};
            if let Err(e)=self.audio.start(s.track(d),true,Some(range)){
                self.notice(e);
            }
        }
    }
    fn selection_input(&mut self){
        if self.lib.list.is_empty(){return;}
        let before_song=self.lib.song;
        self.lib.update_drag(&self.db,get_frame_time());
        let delta=if key(KeyCode::PageUp){-8}else if key(KeyCode::PageDown){8}
          else if key(KeyCode::Up)||mouse_wheel().1>0.{-1}else if key(KeyCode::Down)||mouse_wheel().1<0.{1}else{0};
        if key(KeyCode::Home){self.lib.select(&self.db,0);}
        else if key(KeyCode::End){self.lib.select(&self.db,self.lib.list.len()-1);}
        else {self.lib.advance(&self.db,delta);}
        if self.lib.song!=before_song && self.lib.shuffle.is_none(){self.sound("Tap5");}
        let s=&self.db.songs[self.lib.song];
        let shift=key(KeyCode::Right) as i32-key(KeyCode::Left) as i32;
        let mut diff=(self.lib.diff as i32+shift).rem_euclid(s.charts.len() as i32) as usize;
        for (n,k) in [KeyCode::Key1,KeyCode::Key2,KeyCode::Key3,KeyCode::Key4,KeyCode::Key5,KeyCode::Key6].iter().enumerate(){
            if key(*k)&&n<s.charts.len(){diff=n;}
        }
        if diff!=self.lib.diff{self.change_diff(diff);}
        if key(KeyCode::M)&&!self.lib.challenge{self.cfg.mirror=!self.cfg.mirror;}
        if key(KeyCode::A)&&!self.multi.active(){self.lib.auto=!self.lib.auto;}
        if key(KeyCode::I)&&self.db.chapters[self.lib.chapter].image!=data::CUSTOM{self.toggle_detail();}
    }
    fn toggle_detail(&mut self){
        self.lib.detail=!self.lib.detail;
        self.sound(if self.lib.detail{"songInfoShow"}else{"songInfoHide"});
    }
    fn change_diff(&mut self,d:usize){
        if d==self.lib.diff{return;}
        if self.lib.shuffle.is_some(){self.lib.settle(&self.db);}
        let song=&self.db.songs[self.lib.song];
        let old=self.lib.diff;
        let old_pos=self.lib.badge.pos;
        self.lib.diff=d;
        if self.lib.order>1 {self.lib.sort(&self.db,&self.cfg);}
        if standard(&song.charts[old].difficulty)&&standard(&song.charts[d].difficulty){
            self.lib.badge.teleport(old_pos);
            self.lib.previous_diff=Some(old);
        }else{
            self.lib.badge.teleport(d as f32);
            self.lib.previous_diff=None;
        }
        self.lib.badge.to_after(d as f32,0.01,10.);
        self.sound("Tap1");
    }
    fn add_pick(&mut self){
        if self.lib.add(){self.sound(if self.lib.picks.len()==3{"课题组合成功音效"}else{"Tap1"});}
    }
}
