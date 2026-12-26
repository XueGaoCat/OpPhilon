//! Phira catalog. Networking, decompression and thumbnail creation run off
//! the render thread. The selector and stage continue to use ordinary Songs.
use super::*;
use crate::phira::{Client,Depot,Entry,FILTERS,PAGE_SIZE,Page,Progress,Query};
use std::collections::VecDeque;
use std::sync::{Arc,atomic::{AtomicBool,Ordering},mpsc::{self,Receiver,TryRecvError}};
const TAB:Plate=Plate::top(215.,17.,519.,76.);
const SEARCH:Plate=Plate::top(846.,22.,569.,65.);
const LIST:Plate=Plate::top(223.,198.,588.,576.);
const COVER:Plate=Plate::top(901.,150.,641.,349.);
const ACTION:Plate=Plate::top(1093.,713.,298.,83.);

type ResultRx<T>=Receiver<Result<T,String>>;
type Pictures=(::image::RgbaImage,::image::RgbaImage);
struct ArtJob{url:String,small:bool,rx:ResultRx<Pictures>}
struct Art{url:String,small:bool,tex:Texture2D,blur:Texture2D}

/// Reuse thumbnails when returning to a page. Matching by illustration URL
/// makes outstanding loads harmless after a new search or a quick selection.
#[derive(Default)]
struct ArtCache{
    jobs:Vec<ArtJob>,
    images:VecDeque<Art>,
    failed:Vec<(String,bool)>,
}
impl ArtCache{
    fn get(&self,url:&str,small:bool)->Option<&Art>{
        self.images.iter().find(|item|item.url==url&&item.small==small)
    }
    fn best(&self,url:&str)->Option<&Art>{
        self.get(url,false).or_else(||self.get(url,true))
    }
    fn start(&mut self,e:&Entry,small:bool){
        let url=&e.illustration;
        if url.is_empty() || self.get(url,small).is_some() ||
            self.failed.iter().any(|(u,thumb)|u==url&&*thumb==small) ||
            self.jobs.iter().any(|item|item.url==*url&&item.small==small) ||
            self.jobs.iter().filter(|item|item.small==small).count()>=if small{2}else{1}{return;}
        let entry=e.clone();
        let rx=worker(move||{
            let pixels=api()?.art(&entry,small)?;
            let low=::image::imageops::resize(&pixels,48,27,::image::imageops::FilterType::Triangle);
            Ok((pixels,::image::imageops::blur(&low,2.75)))
        });
        self.jobs.push(ArtJob{url:url.clone(),small,rx});
    }
    fn tick(&mut self){
        for i in (0..self.jobs.len()).rev(){
            let msg=match self.jobs[i].rx.try_recv(){
                Ok(r)=>r,Err(TryRecvError::Empty)=>continue,
                Err(TryRecvError::Disconnected)=>Err("读取曲绘失败".into()),
            };
            let ArtJob{url,small,..}=self.jobs.swap_remove(i);
            let Ok((art,blur))=msg else{self.failed.push((url,small));continue;};
            let upload=|img:&::image::RgbaImage|{
                let t=Texture2D::from_rgba8(img.width() as u16,img.height() as u16,img);
                t.set_filter(FilterMode::Linear);t
            };
            if self.images.iter().filter(|a|a.small==small).count()>=if small{30}else{3}
                && let Some(k)=self.images.iter().position(|a|a.small==small){
                self.images.remove(k);
            }
            self.images.push_back(Art{url,small,tex:upload(&art),blur:upload(&blur)});
        }
    }
}
fn api()->Result<Client,String>{
    static CLIENT:std::sync::OnceLock<Client>=std::sync::OnceLock::new();
    if let Some(existing)=CLIENT.get(){return Ok(existing.clone());}
    let new=Client::new()?;
    Ok(CLIENT.get_or_init(||new).clone())
}
enum Event{Update(Progress),Done(Result<Box<data::Song>,String>)}
struct Install{
    id:u32,name:String,progress:Progress,cancel:Arc<AtomicBool>,rx:Receiver<Event>,
}
impl Drop for Install{fn drop(&mut self){self.cancel.store(true,Ordering::Relaxed);}}

#[derive(Default)]
pub struct Browser{
    pub search:String,
    query:Query,
    focus:bool,
    select_all:bool,
    page:Page,
    cursor:usize,
    loading:Option<ResultRx<Page>>,
    pictures:ArtCache,
    art_at:Option<f64>,
    install:Option<Install>,
    error:Option<String>,
    from_songs:bool,
    // Only --gallery and --smoke use the supplied offline illustrations.
    samples:Vec<usize>,
    fixture:Option<(Depot,PathBuf)>,
}
fn worker<T:Send+'static>(work:impl FnOnce()->Result<T,String>+Send+'static)->ResultRx<T>{
    let (tx,rx)=mpsc::channel();
    std::thread::spawn(move||{let _=tx.send(work());});
    rx
}
fn poll<T>(job:&mut Option<ResultRx<T>>)->Option<Result<T,String>>{
    let r=match job.as_ref()?.try_recv(){
        Ok(r)=>r,
        Err(TryRecvError::Disconnected)=>Err("处理任务意外结束".into()),
        Err(TryRecvError::Empty)=>return None,
    };
    *job=None;Some(r)
}
impl Browser{
    fn selected(&self)->Option<&Entry>{self.page.results.get(self.cursor)}
    fn select(&mut self,n:usize){
        self.cursor=n.min(self.page.results.len().saturating_sub(1));
        self.art_at=Some(get_time()+0.23);
    }
    fn request(&mut self,page:usize){
        self.query.page=page.max(1);
        self.focus=false;
        self.select_all=false;
        self.page=Page::default();
        self.pictures.failed.clear();
        self.select(0);
        self.error=None;
        let query=self.query.clone();
        self.loading=Some(worker(move||api()?.page(&query)));
    }
    fn submit(&mut self){
        self.query.text=self.search.trim().chars().take(160).collect();
        self.search.clone_from(&self.query.text);
        self.request(1);
    }
    fn pages(&self)->usize{self.page.count.div_ceil(PAGE_SIZE).max(1)}
    fn tick(&mut self,db:&Data){
        if let Some(r)=poll(&mut self.loading){
            match r{
                Ok(page)=>{self.page=page;self.select(0);}
                Err(e)=>{self.error=Some(e);}
            }
        }
        self.pictures.tick();
        if self.samples.is_empty(){
            for (i,entry) in self.page.results.iter().enumerate(){
                if installed(db,entry).is_none(){
                    self.pictures.start(entry,true);
                    if i==self.cursor && self.art_at.is_some_and(|t|get_time()>t){
                        self.pictures.start(entry,false);
                    }
                }
            }
        }
    }
    fn install(&mut self,entry:Entry){
        let source=self.fixture.take();
        let cancel=Arc::new(AtomicBool::new(false));
        let (tx,rx)=mpsc::channel();
        self.install=Some(Install{id:entry.id,name:entry.name.clone(),progress:Progress::Connecting,cancel:cancel.clone(),rx});
        std::thread::spawn(move||{
            let notify=|p|!cancel.load(Ordering::Relaxed)&&tx.send(Event::Update(p)).is_ok();
            let result=if let Some((depot,path))=source{
                fs::File::open(path).map_err(|e|e.to_string()).and_then(|f|depot.receive(&entry,f,None,notify))
            }else{
                api().and_then(|client|client.install(&entry,&Depot::default(),notify))
            };
            let _=tx.send(Event::Done(result.map(Box::new)));
        });
    }
    fn edit(&mut self){
        if crate::mobile::available(){
            if self.focus{
                if let Some(result)=crate::mobile::poll_text_input(){
                    self.focus=false;
                    self.select_all=false;
                    if let crate::mobile::TextResult::Text(text)=result{
                        self.search=text.chars().take(160).collect();
                        self.submit();
                    }
                    return;
                }
                if !crate::mobile::is_text_input_open()
                    &&!crate::mobile::begin_text_input("搜索 Phira 谱面",&self.search,160,false){
                    self.focus=false;
                    self.error=Some("无法打开系统输入框".into());
                }
                return;
            }
            if SEARCH.col(0.,SEARCH.w-64.).clicked(){
                self.focus=true;
                self.select_all=true;
                clear_input_queue();
                if !crate::mobile::begin_text_input("搜索 Phira 谱面",&self.search,160,false){
                    self.focus=false;
                    self.error=Some("无法打开系统输入框".into());
                }
            }
            return;
        }
        let ctrl=is_key_down(KeyCode::LeftControl)||is_key_down(KeyCode::RightControl);
        if SEARCH.col(0.,SEARCH.w-64.).clicked()||ctrl&&key(KeyCode::F)||!self.focus&&key(KeyCode::Slash){
            self.focus=true;
            self.select_all=true;
            clear_input_queue();
        }else if pressed()&&!SEARCH.contains(pointer_start()){self.focus=false;self.select_all=false;}
        if !self.focus{return;}
        if ctrl&&key(KeyCode::A){self.select_all=true;}
        if key(KeyCode::Backspace)||key(KeyCode::Delete){
            if self.select_all{self.search.clear();}else{self.search.pop();}
            self.select_all=false;
        }
        let paste=ctrl&&key(KeyCode::V);
        let input=if paste{miniquad::window::clipboard_get().unwrap_or_default()}
            else if ctrl{String::new()}else{std::iter::from_fn(get_char_pressed).collect()};
        for c in input.chars().take(256).filter(|c|!c.is_control()){
            if self.select_all{self.search.clear();self.select_all=false;}
            if self.search.chars().count()<160{self.search.push(c);}
        }
    }
    fn demo(&mut self,db:&Data){
        self.samples=db.chapters.iter().find(|c|c.image=="ExtraSP")
            .unwrap_or(&db.chapters[0]).members.iter().take(PAGE_SIZE).copied().collect();
        self.query=Query{page:1,..Default::default()};
        self.page.results=self.samples.iter().enumerate().map(|(n,&i)|{
            let s=&db.songs[i];let c=&s.charts[0];
            Entry{id:10001+n as u32,name:s.title.clone(),composer:s.composer.clone(),charter:c.charter.clone(),
                illustrator:s.illustrator.clone(),level:c.difficulty.clone(),difficulty:c.level,..Default::default()}
        }).collect();
        self.page.count=self.page.results.len();
        self.select(0);
    }
}
use std::path::PathBuf;

pub fn download_symbol(x:f32,y:f32,scale:f32,c:Color){
    let stroke=|x1:f32,y1:f32,x2:f32,y2:f32|draw_line(x+x1*scale,y+y1*scale,x+x2*scale,y+y2*scale,2.6*scale,c);
    stroke(0.,-16.,0.,7.);
    stroke(-10.,-2.,0.,8.);stroke(0.,8.,10.,-2.);
    stroke(-15.,7.,-15.,15.);stroke(15.,7.,15.,15.);stroke(-16.,15.,16.,15.);
}
fn installed(db:&Data,entry:&Entry)->Option<usize>{
    let id=entry.song_id();
    db.chapters[db.phira()].members.iter().find(|&&i|db.songs[i].id==id).copied()
}
fn level(entry:&Entry)->String{
    if entry.difficulty>0.{format!("{}   {:.1}",entry.difficulty_label(),entry.difficulty)}
    else if entry.level.is_empty(){"?  ".into()}else{entry.level.clone()}
}
fn progress(p:Progress)->(String,f32){
    match p{
        Progress::Connecting=>("正在连接…".into(),0.),
        Progress::Receiving(n,total)=>{
            let mb=n as f32/1048576.;
            if let Some(max)=total{let v=(n as f64/max.max(1) as f64).clamp(0.,1.) as f32;
                (format!("{:.0}%    ·    {mb:.1} MB",100.*v),v)
            }else{(format!("{mb:.1} MB"),0.)}
        }
        Progress::Checking=>("正在校验谱面…".into(),1.),
        Progress::Preparing=>("正在处理曲绘…".into(),1.),
    }
}
impl App{
    pub fn open_phira(&mut self){
        self.workshop.from_songs=self.scene==Songs && self.lib.chapter==self.db.phira();
        self.lib.chapter=self.db.phira();
        self.lib.challenge=false;
        self.lib.picks.clear();
        self.lib.detail=false;
        self.workshop.focus=false;
        if self.temporary{
            if self.workshop.samples.is_empty(){self.workshop.demo(&self.db);}
        }else if self.workshop.page.results.is_empty() && self.workshop.loading.is_none(){
            self.workshop.submit();
        }
        self.go(PhiraOnline);
    }
    pub fn poll_install(&mut self){
        let Some(job)=self.workshop.install.as_mut() else{return;};
        let r=loop {
            match job.rx.try_recv(){
                Ok(Event::Update(p))=>job.progress=p,
                Ok(Event::Done(result))=>break result,
                Err(TryRecvError::Empty)=>return,
                Err(TryRecvError::Disconnected)=>break Err("下载任务已结束，请重试".to_owned()),
            }
        };
        self.workshop.install=None;
        match r{
            Ok(song)=>{
                let name=song.title.clone();
                let before=self.db.songs.len();
                self.db.add_phira(*song);
                self.lib.refresh_stats(&self.db,&self.cfg);
                if self.lib.chapter==self.db.phira()&&self.scene==Songs{self.lib.sort(&self.db,&self.cfg);}
                if before!=self.db.songs.len(){self.sound("Tap4");self.notice(format!("已下载    {name}"));}
            }
            Err(msg)=>self.notice(msg),
        }
    }
    fn downloaded(&mut self){
        let ids=&self.db.chapters[self.db.phira()].members;
        if ids.is_empty(){self.notice("还没有下载的谱面，选择一张在线谱面即可下载");return;}
        let selected=self.workshop.selected().and_then(|e|installed(&self.db,e));
        let i=selected.or_else(||ids.contains(&self.lib.song).then_some(self.lib.song)).unwrap_or(ids[0]);
        self.sound("Tap1");self.play_downloaded(i);
    }

    fn phira_header(&mut self)->bool{
        let b=&mut self.workshop;
        let back_pressed=back();
        if back_pressed {
            if b.focus{b.focus=false;b.select_all=false;b.search.clone_from(&b.query.text);return false;}
            if b.from_songs{self.select_chapter(self.db.phira(),false);}else{self.go(Chapters);}
            self.sound("Tap2");return true;
        }
        let count=self.db.chapters[self.db.phira()].members.len();
        let brand=TAB.col(0.,144.);let active=TAB.col(144.,174.);let local=TAB.col(318.,201.);
        brand.fill(a(BLACK,0.77));
        brand.caption("Phira",35.,WHITE);
        active.fill(WHITE);active.caption("在线谱面",24.,INK);
        local.fill(a(BLACK,if local.hover(){0.81}else{0.53}));
        local.caption(&format!("已下载   {count}"),23.,WHITE);
        if local.clicked(){self.downloaded();return true;}
        if !self.temporary{b.edit();}
        let search=SEARCH;
        if !self.temporary&&search.col(search.w-64.,64.).clicked(){
            b.search.clear();b.focus=true;
            if !b.query.text.is_empty(){b.submit();}
        }
        let submit=search.col(search.w+3.,110.);
        search.fill(a(BLACK,if b.focus{0.78}else{0.54}));
        let x=search.x+29.;
        let y=search.cy();
        if b.focus{search.row(search.y+search.h-3.,3.).fill(CYAN_LIGHT);}
        let txt=if b.search.is_empty(){if b.focus{"输入曲名或按 Ctrl + V 粘贴链接"}else{"搜索曲名、谱面 ID 或链接"}}else{&b.search};
        let tint=if b.search.is_empty(){a(WHITE,0.58)}else if b.focus && b.select_all{CYAN_LIGHT}else{WHITE};
        trimmed(txt,x,y,24.,search.w-99.,tint);
        if !b.search.is_empty(){
            let x=search.x+search.w-34.;
            for sign in [1.,-1.]{draw_line(x-8.,y-8.*sign,x+8.,y+8.*sign,1.8,a(WHITE,0.87));}
        }
        submit.fill(if submit.hover(){CYAN_LIGHT}else{WHITE});
        let x=submit.cx()-3.; draw_circle_lines(x,y-2.,11.,2.7,INK);draw_line(x+8.,y+5.,x+17.,y+14.,2.6,INK);
        if !self.temporary && (submit.clicked()||b.focus&&key(KeyCode::Enter)||active.clicked()||key(KeyCode::F5)){
            b.submit();return true;
        }
        false
    }


    fn phira_list(&mut self){
        let b=&mut self.workshop;
        let filters=LIST.row(127.,52.);
        for (i,name) in FILTERS.iter().enumerate(){
            let p=filters.col(i as f32*115.,109.);
            let active=b.query.filter==i;
            p.fill(if active{WHITE}else{a(BLACK,if p.hover(){0.64}else{0.38})});
            p.caption(name,21.,if active{INK}else{WHITE});
            if !self.temporary&&p.clicked(){
                b.query.filter=i;
                if b.query.id().ok().flatten().is_some(){b.search.clear();}
                b.submit();return;
            }
        }
        let refresh=filters.col(464.,124.);
        refresh.fill(a(BLACK,if refresh.hover(){0.55}else{0.36}));
        refresh.caption(if b.samples.is_empty(){"刷新"}else{"本地预览"},20.,a(WHITE,0.87));
        if !self.temporary && refresh.clicked(){b.request(b.query.page);return;}
        let len=b.page.results.len();
        let direction=if b.focus{0}else if key(KeyCode::Up)||mouse_wheel().1>0.{-1}
            else if key(KeyCode::Down)||mouse_wheel().1<0.{1}else{0};
        let mut pick=None;
        if direction!=0&&len>0{
            pick=Some((b.cursor as i32+direction).clamp(0,len as i32-1) as usize);
        }
        for (i,e) in b.page.results.iter().enumerate(){
            let y=LIST.y+96.*i as f32;
            let selected=i==b.cursor;
            let mut p=LIST.row(y,90.);
            if selected{p=p.col(-13.,p.w+26.);p.shadow(16.,0.43);}
            let fill=if selected{WHITE}else{a(BLACK,if p.hover(){0.68}else{0.41})};
            let tint=if selected{INK}else{WHITE};
            p.fill(fill);
            let local=installed(&self.db,e);
            let pic=p.col(0.,125.);
            if let Some(id)=local.or_else(||b.samples.get(i).copied()){
                pic.cover(&self.db.songs[id].thumb,WHITE);
            }else if let Some(art)=b.pictures.get(&e.illustration,true).or_else(||b.pictures.best(&e.illustration)){
                cover_texture(art.tex.clone(),pic.x,pic.y,pic.w,pic.h,slant(pic.h),WHITE);
            }else{pic.cover("Phira",a(WHITE,0.55));}
            if selected{pic.col(0.,7.).fill(CYAN_LIGHT);}
            let x=p.left(y+30.)+147.;
            trimmed(&e.name,x,y+32.,28.,p.w-290.,tint);
            trimmed(if e.composer.is_empty(){"—"}else{&e.composer},x-9.,y+65.,19.,p.w-292.,a(tint,0.7));
            let info=p.col(p.w-124.,120.);
            info.row(y+21.,48.).col(0.,1.5).fill(a(tint,0.19));
            middle(&level(e),info.cx(),p.cy()-7.,21.,115.,tint);
            if local.is_some(){
                center("已下载",info.cx()-6.,p.cy()+19.,15.,if selected{color_u8!(15,111,138,255)}else{CYAN_LIGHT});
            }else{center(&format!("#{}",e.id),info.cx()-6.,p.cy()+19.,15.,a(tint,0.57));}
            if p.clicked(){pick=Some(i);}
        }
        if let Some(i)=pick && i!=b.cursor{b.select(i);self.sound("Tap5");}
        let b=&mut self.workshop;
        if len==0{
            let mid=LIST.row(342.,191.);
            mid.fill(a(BLACK,0.42));
            let caption=if b.loading.is_some(){"正在获取谱面…"}else if let Some(e)=&b.error{e}else{"没有找到匹配的谱面"};
            middle(caption,mid.cx(),mid.cy()-23.,28.,mid.w-50.,WHITE);
            if b.loading.is_some(){
                let phase=(get_time() as f32*1.4).fract();
                mid.row(mid.cy()+24.,4.).col(135.+(1.-(phase*2.-1.).abs())*231.,84.).fill(CYAN_LIGHT);
            }else{
                let retry=mid.row(mid.cy()+13.,54.).col(175.,232.);
                retry.fill(WHITE);
                retry.caption(if b.error.is_some(){"重新连接"}else{"查看全部谱面"},21.,INK);
                if retry.clicked()&&!self.temporary{
                    if b.error.is_none(){b.search.clear();b.query.filter=0;}
                    b.submit();
                }
            }
        }else{
            let page=b.query.page.max(1);
            let bar=LIST.row(798.,58.);
            let mut change=None;
            for (i,dir) in [(0,-1.),(1,1.)]{
                let p=bar.col(if i==0{0.}else{bar.w-98.},98.);
                let enabled=if i==0{page>1}else{page<b.pages()};
                let opacity=if enabled{1.}else{0.32};
                p.fill(a(BLACK,if enabled && p.hover(){0.7}else{0.39}));
                arrow(p.cx(),p.cy(),dir,a(WHITE,opacity));
                let hot=if i==0{key(KeyCode::Left)||key(KeyCode::PageUp)}else{key(KeyCode::Right)||key(KeyCode::PageDown)};
                if enabled && (p.clicked()||!b.focus&&hot){change=Some(if i==0{page-1}else{page+1});}
            }
            middle(&format!("{page}   /   {}       ·       {} 张谱面",b.pages(),b.page.count),bar.cx(),bar.cy(),21.,371.,a(WHITE,0.88));
            if let Some(next)=change && !self.temporary {b.request(next);}
        }
    }
    fn phira_details(&mut self){
        let b=&mut self.workshop;
        let cover=COVER;
        let panel=cover.row(cover.y,543.);
        let entry=b.selected().cloned();
        let local=entry.as_ref().and_then(|e|installed(&self.db,e));
        panel.shadow(30.,0.36);
        panel.fill(a(BLACK,0.64));
        if let Some(i)=local.or_else(||b.samples.get(b.cursor).copied()){
            cover.cover(&self.db.songs[i].cover,WHITE);
        }else if let Some(picture)=entry.as_ref().and_then(|e|b.pictures.best(&e.illustration)) {
            cover_texture(picture.tex.clone(),cover.x,cover.y,cover.w,cover.h,slant(cover.h),WHITE);
        }else{
            cover.cover("Phira",WHITE);
            if !b.pictures.jobs.is_empty(){
                cover.row(cover.y+cover.h-3.,3.).fill(a(CYAN_LIGHT,0.83));
            }else if entry.is_some(){
                let strip=cover.row(cover.y+cover.h-43.,43.);
                strip.fill(a(BLACK,0.56));strip.caption("曲绘暂不可用",19.,WHITE);
            }
        }
        let Some(e)=entry else{
            center("Phira",panel.left(563.)+panel.w/2.,563.,43.,WHITE);
            center("已下载的谱面可离线游玩",panel.left(622.)+panel.w/2.,622.,24.,a(WHITE,0.73));
            return;
        };
        let tag=cover.col(0.,158.).row(cover.y,53.);
        tag.fill(a(BLACK,0.76));tag.caption(&format!("#{}",e.id),22.,WHITE);
        if let Some(r)=e.rating{
            let score=cover.col(cover.w-135.,135.).row(cover.y,53.);
            score.fill(a(BLACK,0.71));score.caption(&format!("好评  {:.0}%",r*100.),18.,WHITE);
        }
        let x=|y|panel.left(y)+31.;
        trimmed(&e.name,x(542.),542.,37.,440.,WHITE);
        middle(&level(&e),panel.left(542.)+panel.w-99.,542.,25.,151.,CYAN_LIGHT);
        for (i,(name,s)) in [("Music",e.composer.as_str()),("Chart",e.charter.as_str()),("Illustration",e.illustrator.as_str())].iter().enumerate(){
            let y=586.+i as f32*37.;
            label(name,x(y),y,18.,a(WHITE,0.54));
            trimmed(if s.is_empty(){"—"}else{s},x(y)+135.,y,21.,440.,WHITE);
        }
        let action=ACTION;
        let mut play=false;
        if let Some(job)=&b.install{
            let cancel=job.cancel.load(Ordering::Relaxed);
            let (caption,t)=progress(job.progress);
            let name=if e.id==job.id{"当前谱面"}else{&job.name};
            trimmed(name,cover.left(733.)+3.,733.,19.,303.,a(WHITE,0.63));
            fit(&caption,cover.left(769.)+3.,769.,24.,310.,WHITE);
            action.fill(a(BLACK,0.63));
            action.caption(if cancel{"正在取消…"}else{"取消下载"},26.,WHITE);
            if action.clicked(){job.cancel.store(true,Ordering::Relaxed);}
            let track=cover.row(802.,4.);
            track.fill(a(WHITE,0.15));
            if t>0.{track.col(0.,track.w*t).fill(CYAN_LIGHT);}
            else{track.col((get_time() as f32).sin().mul_add(0.5,0.5)*(track.w-94.),94.).fill(CYAN_LIGHT);}
        }else{
            action.fill(if action.hover(){CYAN_LIGHT}else{WHITE});
            let hot=!b.focus&&key(KeyCode::Enter);
            if let Some(id)=local{
                let s=&self.db.songs[id];let c=&s.charts[0];
                fit(&format!("已下载     /     {}    ·    {} Notes",c.format,c.notes),cover.left(755.),755.,21.,320.,WHITE);
                chapters::play_triangle(action.cx()-86.,action.cy(),26.,2.9,INK);
                center("进入选曲",action.cx()+21.,action.cy(),30.,INK);
                play=hot||action.clicked();
            }else{
                download_symbol(action.cx()-84.,action.cy(),0.94,INK);
                center("下载谱面",action.cx()+20.,action.cy(),30.,INK);
                fit("仅下载你有权使用的谱面包",cover.left(755.)+2.,755.,19.,312.,a(WHITE,0.68));
                if (!self.temporary||b.fixture.is_some()) && (action.clicked()||hot){
                    b.install(e);self.sound("Tap4");return;
                }
            }
        }
        if let Some(id)=local&&play{self.sound("Tap1");self.play_downloaded(id);}
    }
    pub fn phira_online(&mut self){
        self.workshop.tick(&self.db);
        let b=&self.workshop;
        let local=b.selected().and_then(|e|installed(&self.db,e)).or_else(||b.samples.get(b.cursor).copied());
        if let Some(i)=local{
            menu_bg(&self.db.songs[i].blur,0.56,self.grid_time(),0.82);
        }else if let Some(art)=b.selected().and_then(|e|b.pictures.best(&e.illustration)){
            let b=bounds();
        cover_texture(art.blur.clone(),b.x,b.y,b.w,b.h,0.,WHITE);
            full_rect(a(BLACK,0.56));
            TriGrid::Menu.draw(self.grid_time(),0.82);
        }else{menu_bg("PhiraBlur",0.53,self.grid_time(),0.82);}
        if self.phira_header(){return;}
        self.phira_list();
        self.phira_details();
    }
    pub(crate) fn smoke_source(&mut self,root:PathBuf,file:PathBuf){
        assert!(self.temporary);
        let mut entry=self.workshop.selected().unwrap().clone();
        entry.name="Christmas".into();entry.level="SP".into();entry.difficulty=0.;
        self.workshop.page.results[self.workshop.cursor]=entry;
        self.workshop.fixture=Some((Depot::at(root),file));
    }

    /// Interactive renderer exercised with public metadata and pictures only.
    /// Rapid selection while a full-size image is in flight must not mix covers.
    pub async fn check_live_art(&mut self){
        assert!(self.temporary);
        fs::create_dir_all("target/ref").unwrap();
        self.lib.chapter=self.db.phira();
        self.go(PhiraOnline);
        self.workshop.query.filter=1;
        self.workshop.request(1);
        let start=get_time();
        for pass in 0..2{
            loop{
                clear_background(BLACK);
                begin_pointer(motion::idle_position(),false,false,false);
                self.page_time=1.3;
                self.draw();
                let b=&self.workshop;
                let n=b.page.results.iter().filter(|e|b.pictures.get(&e.illustration,true).is_some()).count();
                let full=b.selected().is_some_and(|e|b.pictures.get(&e.illustration,false).is_some());
                if n==PAGE_SIZE&&full || b.error.is_some() || get_time()-start>50.{
                    eprintln!("Phira view {}: {n} thumbnails, selected {:?}, full={full}, error={:?}",pass+1,b.selected().map(|e|e.id),b.error);
                    get_screen_data().export_png(&format!("target/ref/phira-live-{pass}.png"));
                    assert!(full&&n==PAGE_SIZE);
                    break;
                }
                next_frame().await;
            }
            let before=self.workshop.selected().unwrap().id;
            self.workshop.select(4);
            self.workshop.select(1);
            self.workshop.select(3);
            if pass==0{
                let b=&self.workshop;
                let e=b.selected().unwrap();
                assert_ne!(before,e.id);
                assert_eq!(b.pictures.best(&e.illustration).unwrap().url,e.illustration);
            }
            next_frame().await;
        }
    }
}

