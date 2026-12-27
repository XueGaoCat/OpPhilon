use crate::play::Stats;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{collections::{BTreeMap,BTreeSet}, fs, io, path::Path};
use std::{collections::HashMap, sync::{LazyLock,RwLock}};

pub const CUSTOM:&str="Custom";
pub const RANDOM_ID:&str="Random.SobremSilentroom.0";
pub const RANDOM_LETTERS:[&str;6]=["R","A","N","D","O","M"];
static CHAPTER_MEDIA:LazyLock<RwLock<HashMap<String,String>>>=LazyLock::new(Default::default);

pub fn media_path(path:&str)->String{
    CHAPTER_MEDIA.read().unwrap().get(path).cloned().unwrap_or_else(||path.into())
}

#[derive(Deserialize, Debug, Clone)]
pub struct Chart {
    pub difficulty: String,
    pub level: f32,
    pub charter: String,
    pub path: String,
    pub audio: Option<String>,
    pub cover: Option<String>,
    pub blur: Option<String>,
    #[serde(default)]
    pub source:String,
    #[serde(default)]
    pub format:String,
    #[serde(default)]
    pub notes:u32,
    /// Per-package offset in seconds, separate from user calibration.
    #[serde(default)]
    pub offset:f32,
    #[serde(default)]
    pub speed_170:bool,
    /// Native display aspect ratio used by Phira (`aspectRatio`, 16:9 by default).
    #[serde(default="default_aspect_ratio")]
    pub aspect_ratio:f32,
    /// Keep `aspect_ratio` even on narrower devices instead of stretching.
    #[serde(default)]
    pub force_aspect_ratio:bool,
}
pub fn default_aspect_ratio()->f32{16./9.}
impl Chart {
    pub fn key_name(&self)->&str{
        match self.source.as_str(){"LY"=>"LY","Phira"=>"Phira",CUSTOM=>CUSTOM,_=>&self.difficulty}
    }
    pub fn short_name(&self)->&str{
        if self.difficulty=="Legacy"{"LY"}else{&self.difficulty}
    }
    pub fn name(&self)->String {
        let d = self.difficulty.replace("_Error", " ?");
        if self.level==0. {d} else {format!("{}  Lv.{}", d,self.level as u32)}
    }
}
#[derive(Deserialize, Clone)]
pub struct Variant {
    pub audio:String, pub charts:Vec<Chart>,
}
#[derive(Deserialize, Clone)]
pub struct Song {
    pub id:String, pub title:String, pub composer:String, pub illustrator:String,
    pub chapter:String, pub chapter_label:String, pub cover:String, pub thumb:String, pub blur:String,
    pub audio:String, pub preview_start:f32, pub preview_end:f32,
    pub charts:Vec<Chart>,
    #[serde(default)] pub variants:Vec<Variant>,
}
impl Song {
    pub fn branch(&self,d:usize,letter:usize)->Option<(&Chart,&str)>{
        if self.id!=RANDOM_ID||letter>=RANDOM_LETTERS.len(){return None;}
        let difficulty=self.charts.get(d)?.key_name();
        let variant=self.variants.get(letter)?;
        let chart=variant.charts.iter().find(|c|c.key_name()==difficulty)?;
        Some((chart,chart.audio.as_deref().unwrap_or(&variant.audio)))
    }
    pub fn art(&self,d:usize)->&str {self.charts[d].cover.as_deref().unwrap_or(&self.cover)}
    pub fn backdrop(&self,d:usize)->&str {self.charts[d].blur.as_deref().unwrap_or(&self.blur)}
    pub fn track(&self,d:usize)->&str { self.charts[d].audio.as_deref().unwrap_or(&self.audio) }
    pub fn key(&self,d:usize)->String {format!("{}:{}",self.id,self.charts[d].key_name())}
    pub fn diff(&self,d:&str)->usize { self.charts.iter().position(|c|c.key_name()==d)
        .or_else(||self.charts.iter().position(|c|c.difficulty==d||c.short_name()==d))
        .or_else(||self.charts.iter().position(|c|c.difficulty=="IN")).unwrap_or(0) }
}
#[derive(Deserialize)]
struct Imported {songs:Vec<Song>,legacy:Vec<Attachment>}
#[derive(Deserialize)]
struct Attachment{id:String,chart:Chart}
#[derive(Deserialize)]
pub struct FileEntry{
    pub id:String,pub part:usize,
    pub title:String, pub author:String, pub date:String, pub category:String, pub extra:String,
    pub body:String, pub folder:usize,
}
pub struct Chapter{
    pub name:String, pub subtitle:String, pub image:String, pub members:Vec<usize>,
}
impl Chapter{
    pub fn community(&self)->bool{matches!(self.image.as_str(),"Phira"|CUSTOM)}
    pub fn missing(&self)->bool{self.members.is_empty()&&!self.community()}
}
pub struct Data {
    pub songs:Vec<Song>, pub chapters:Vec<Chapter>, pub files:Vec<FileEntry>,
    pub tips:Vec<String>,pub credits:Vec<String>,pub avatars:Vec<String>,pub licenses:String,
    pub original_songs:usize,
}

fn load<T:DeserializeOwned>(name:&str)->Result<T,String>{
    let file=format!("assets/{name}.json");
    let bytes=fs::read(&file).map_err(|e|format!("读取 {file} 失败  {e}"))?;
    serde_json::from_slice(&bytes).map_err(|e|format!("{file} 格式错误  {e}"))
}

impl Data {
    pub fn load()->Result<Self,String>{
        let mut songs:Vec<Song>=load("catalog")?;
        let mounted=crate::assets_pack::chapters::mount(Path::new("."),&mut songs)?;
        let original_songs=mounted.originals;
        let split=!mounted.labels.is_empty();
        if Path::new("assets/extra/catalog.json").is_file(){
            let extra:Imported=load("extra/catalog")?;
            for add in extra.legacy {
                let song=songs.iter_mut().find(|s|s.id==add.id)
                    .ok_or_else(||format!("未找到 Legacy 原曲 {}",add.id))?;
                if song.charts.iter().any(|c|c.key_name()==add.chart.key_name()){
                    return Err(format!("Legacy 重复导入 {}",song.id));
                }
                song.charts.push(add.chart);
            }
            songs.extend(extra.songs);
        }
        let mut chapters=vec![Chapter{image:"AllSong".into(),name:"全部曲目".into(),subtitle:"Phigros".into(),members:Vec::new()}];
        let mut groups=BTreeMap::<String,usize>::new();
        let mut add_group=|id:&str,label:&str|{
            *groups.entry(id.to_string()).or_insert_with(||{
                let (name,sub)=match id{
                    "ExtraSP"=>("特殊难度 精选集","Special"),
                    "ExtraDL"=>("已删除曲目","Deleted"),
                    "Single"=>("单曲精选集","Single"),
                    "MainStoryLegacy"=>("过去的章节","Legacy"),
                    "MainStory5"=>("霓虹灯牌","第五章"),
                    "MainStory6"=>("方舟蜃景","第六章"),
                    "MainStory7"=>("时钟链接","第七章"),
                    "MainStory8"=>("凌日潮汐","第八章"),
                    "MainStory9"=>("穹顶孤舟","第九章"),
                    "SideStory1"=>("忘忧宫","支线章节一"),
                    "SideStory2"=>("弭刻日","支线章节二"),
                    "SideStory3"=>("盗乐行","支线章节三"),
                    "SideStory4"=>("无相乡","支线章节四"),
                    "Camellia"=>("かめりあ","精选集"),
                    _=>(label,"额外章节"),
                };
                let image=if id=="MainStory8" {"MainStory8_2"} else {id};
                chapters.push(Chapter{image:image.into(),name:name.into(),subtitle:sub.into(),members:vec![]});
                chapters.len()-1
            })
        };
        for (id,label) in &mounted.labels {add_group(id,label);}
        for s in &songs{
            if s.charts.is_empty() {return Err(format!("{} 缺少谱面",s.title));}
            if s.chapter!="Introduction" {add_group(&s.chapter,&s.chapter_label);}
        }
        for (i,s) in songs.iter().enumerate() {
            if s.chapter=="Introduction" {continue;}
            let idx=groups[&s.chapter];
            chapters[idx].members.push(i);chapters[0].members.push(i);
        }
        if !split&&chapters[0].members.is_empty(){return Err("没有可播放的曲目".into())}
        // Keep the numerical indices used by the original song files and
        // saves. Reorder only the cards after grouping has finished.
        chapters.push(Chapter{image:crate::phira::CHAPTER.into(),name:"Phira 精选集".into(),subtitle:"Phira".into(),members:vec![]});
        chapters.push(Chapter{image:CUSTOM.into(),name:"自定义谱面".into(),subtitle:"Custom".into(),members:vec![]});
        chapters[1..].sort_by_key(|c|match c.image.as_str(){"ExtraSP"=>0,"ExtraDL"=>1,"Phira"=>2,CUSTOM=>3,_=>4});
        if Path::new("assets/song_order.json").is_file(){
            let ids:Vec<String>=load("song_order")?;
            let order=ids.iter().enumerate().map(|(i,id)|(id.as_str(),i)).collect::<BTreeMap<_,_>>();
            chapters[0].members.sort_by_key(|&i|order.get(songs[i].id.as_str()).copied().unwrap_or(usize::MAX));
        }else{
            chapters[0].members.sort_by_key(|&i|match songs[i].chapter.as_str(){
                "MainStoryLegacy"=>0,"Single"=>2,_=>1
            });
        }
        *CHAPTER_MEDIA.write().unwrap()=mounted.media;
        Ok(Self{songs,chapters,original_songs,files:load("collection")?,tips:load("tips")?,
            credits:load("credits")?,avatars:load("avatars")?,
            licenses:fs::read_to_string("assets/licenses.txt").unwrap_or_default()})
    }

    pub fn song_index(&self,id:&str)->Option<usize>{
        self.songs.iter().position(|s|s.id.split('.').next()==Some(id))
    }
    pub fn find(&self,id:&str)->usize{self.song_index(id).unwrap_or_default()}
    pub fn phira(&self)->usize{
        self.chapters.iter().position(|c|c.image==crate::phira::CHAPTER).expect("Phira chapter")
    }
    pub fn custom(&self)->usize{
        self.chapters.iter().position(|c|c.image==CUSTOM).expect("Custom chapter")
    }
    pub fn local_song_count(&self)->usize{
        self.songs.len()-self.chapters.iter().filter(|c|c.community()).map(|c|c.members.len()).sum::<usize>()
    }
    // Keep community scores, backgrounds and the challenge pool independent.
    pub fn add_phira(&mut self,song:Song)->usize{
        self.add_community(self.phira(),song)
    }
    pub fn add_custom(&mut self,song:Song)->usize{
        self.add_community(self.custom(),song)
    }
    fn add_community(&mut self,index:usize,song:Song)->usize{
        let ids=&mut self.chapters[index].members;
        if let Some(&old)=ids.iter().find(|&&i|self.songs[i].id==song.id){return old;}
        let id=self.songs.len();
        self.songs.push(song);
        ids.push(id);
        id
    }
}
#[derive(Clone,Serialize,Deserialize)]
#[serde(default)]
pub struct Profile{
    pub name:String,pub bio:String,pub avatar:usize,pub background:usize,pub splash:u8,
    pub music:f32,pub effects:f32,pub hits:f32,pub offset:f32,pub scale:f32,
    pub dim:f32,pub fx:bool,pub show_acc:bool,pub show_info:bool,pub mirror:bool,
    pub hit_style:crate::play::HitStyle,
    pub skin:Option<String>,
    pub font:String,
    pub play_area:crate::ui::play_area::PlayArea,
    pub buffer:u32,pub chapter:usize,pub last_song:usize,pub difficulty:String,pub plays:u32,
    pub chapter_image:String,pub last_song_id:String,pub background_id:String,
    pub records:BTreeMap<String,Stats>,pub challenge:u32,pub challenge_level:u32,
    pub order:usize,pub reverse:bool,
    pub hit_enabled:bool,pub highlight:bool,pub fc_indicator:bool,pub low_res:bool,
    pub read_files:BTreeSet<String>,pub viewed_art:BTreeSet<String>,
}
impl Default for Profile {
    fn default()->Self{
        Self{name:"Pigeon".into(),bio:"".into(),avatar:30,background:0,splash:4,music:0.6,effects:0.6,hits:0.7,
            offset:0.,scale:1.,dim:0.59,fx:true,show_acc:false,show_info:true,mirror:false,buffer:0,
            hit_style:Default::default(),skin:None,font:crate::typeface::NOTO.into(),
            play_area:Default::default(),
            chapter:0,last_song:143,difficulty:"IN".into(),plays:0,records:BTreeMap::new(),challenge:0,challenge_level:0,
            chapter_image:String::new(),last_song_id:String::new(),background_id:String::new(),
            order:0,reverse:false,hit_enabled:true,highlight:true,fc_indicator:true,low_res:false,
            read_files:BTreeSet::new(),viewed_art:BTreeSet::new()}
    }
}
impl Profile {
    pub fn load(data:&Data)->Self {
        let mut me:Self=fs::read("save/profile.json").ok().and_then(|b|serde_json::from_slice(&b).ok()).unwrap_or_default();
        me.avatar=me.avatar.min(data.avatars.len().saturating_sub(1));
        me.background=data.songs[..data.local_song_count()].iter().position(|s|s.id==me.background_id)
            .unwrap_or_else(||me.background.min(data.local_song_count().saturating_sub(1)));
        me.restore_selection(data);
        me.splash=me.splash.clamp(2,4);
        me.play_area=me.play_area.normalized();
        me
    }
    pub(crate) fn restore_selection(&mut self,data:&Data){
        self.last_song=data.songs.iter().position(|s|s.id==self.last_song_id)
            .or_else(||(self.last_song<data.original_songs).then_some(self.last_song))
            .unwrap_or_else(||data.find("Glaciaxion"));
        let chapter=if self.chapter_image.is_empty(){
            // Saves written before the two imported collections held only an index.
            data.chapters.iter().enumerate().filter(|(_,c)|!c.community()&&!matches!(c.image.as_str(),"ExtraSP"|"ExtraDL"))
                .nth(self.chapter).map(|(i,_)|i)
        }else{data.chapters.iter().position(|c|c.image==self.chapter_image)};
        self.chapter=chapter.unwrap_or(0);
    }
    pub fn save(&self)->io::Result<()>{
        fs::create_dir_all("save")?;
        fs::write("save/profile.tmp",serde_json::to_vec_pretty(self)?)?;
        fs::rename("save/profile.tmp","save/profile.json")
    }
    pub fn best(&self,song:&Song,d:usize)->Stats{
        self.records.get(&song.key(d)).copied().unwrap_or_default()
    }
    pub fn record(&mut self,song:&Song,d:usize,stats:Stats) {
        self.plays+=1;
        let prev=self.records.entry(song.key(d)).or_default();
        if stats.score>=prev.score { *prev=stats; }
    }
    pub fn rks(&self,songs:&[Song])->f32 {
        let (mut ranks,mut phis)=(vec![],vec![]);
        for s in songs {
            if matches!(s.chapter.as_str(),"Introduction"|"Phira"|CUSTOM){continue}
            for (i,c) in s.charts.iter().enumerate(){
                if !matches!(c.difficulty.as_str(),"EZ"|"HD"|"IN"|"AT"){continue}
                let b=self.best(s,i);
                if b.accuracy>=0.70 {ranks.push(((b.accuracy-0.55)/0.45).powi(2)*c.level);}
                if b.score==1_000_000 {phis.push(c.level);}
            }
        }
        ranks.sort_by(|a,b|b.total_cmp(a));
        phis.sort_by(|a,b|b.total_cmp(a));
        (0.0+ranks.iter().take(27).sum::<f32>()+phis.iter().take(3).sum::<f32>())/30.
    }
}
pub fn grade(s:Stats)->&'static str{
    if s.score==1_000_000 {"φ"}
    else if s.total>0 && s.max_combo==s.total {"FC"}
    else {match s.score { 960_000.. =>"V",920_000.. =>"S",880_000.. =>"A",820_000.. =>"B",700_000.. =>"C",_=>"F"}}
}

pub fn resolve_audio(path:&str)->String{
    if path.starts_with("assets/video/") || path.starts_with("assets/sfx/"){return media_path(path)}
    if let (Some(base),Some(name))=(std::env::var_os("PHIGROS_ASSETS"),Path::new(path).file_name())
        && path.contains("/AudioClip/") {
        return Path::new(&base).join("AudioClip").join(name).to_string_lossy().into_owned()
    }
    path.into()
}


