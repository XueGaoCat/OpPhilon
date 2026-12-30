//! A chart lives in a directory named after its public ID. Archive member
//! names only select streams: never join a path from a ZIP or YAML to disk.
use super::{Entry,Progress,http};
use crate::{data::{Chart,Song},play::Play};
use image::{DynamicImage,ImageReader,imageops::FilterType};
use rodio::{Decoder,Source};
use serde::{Deserialize,Serialize};
use std::{fs::{self,File},io::{Cursor,Read,Seek},path::{Path,PathBuf},sync::atomic::{AtomicU64,Ordering}};
use zip::ZipArchive;
mod local;

const MIB:u64=1<<20;
const MUSIC:&[&str]=&["mp3","ogg","wav","m4a","mp4","flac","aac"];
const ART:&[&str]=&["png","jpg","jpeg","webp"];
const CHART:&[&str]=&["json","pec","pgr","rpe","pbc"];
static SEQUENCE:AtomicU64=AtomicU64::new(1);

pub(crate) fn picture(bytes:&[u8])->Result<DynamicImage,String>{
    let mut reader=ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_|"无法识别曲绘")?;
    let mut limits=image::Limits::default();
    limits.max_image_width=Some(8192);
    limits.max_image_height=Some(8192);
    limits.max_alloc=Some(160*MIB);
    reader.limits(limits);
    reader.decode().map_err(|_|"曲绘格式不支持或图片过大".into())
}
pub(super) fn jpeg(source:&DynamicImage,w:u32,h:u32)->Result<Vec<u8>,String>{
    let small=source.resize(w.min(source.width()),h.min(source.height()),FilterType::Triangle).into_rgb8();
    let mut data=Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data,91).encode_image(&small)
        .map_err(|_|"生成曲绘失败")?;
    Ok(data)
}

#[derive(Default,Deserialize)]
#[serde(default,rename_all="camelCase")]
struct Info{
    chart:String,
    #[serde(alias="song")]
    music:String,
    #[serde(alias="picture",alias="image",alias="background")]
    illustration:String,
    preview_start:Option<f32>,
    preview_end:Option<f32>,
    offset:Option<f32>,
    use_rpe_170_speed:Option<bool>,
    aspect_ratio:Option<f32>,
    force_aspect_ratio:Option<bool>,
    #[serde(flatten)]
    tags:std::collections::BTreeMap<String,serde_yaml::Value>,
}
impl Info{
    fn aspect(&self)->f32{
        self.aspect_ratio.filter(|v|v.is_finite()&&(0.2..=8.).contains(v)).unwrap_or_else(crate::data::default_aspect_ratio)
    }
    fn force_aspect(&self)->bool{self.force_aspect_ratio.unwrap_or(false)}
    fn plain(s:&str)->Self{
        let mut info=Self::default();
        for line in s.lines(){
            let Some((k,v))=line.split_once(':') else{continue};
            let v=v.trim();
            match k.trim().to_ascii_lowercase().as_str(){
                "chart"=>info.chart=v.into(),
                "music"|"song"=>info.music=v.into(),
                "picture"|"illustration"|"image"|"background"=>info.illustration=v.into(),
                "previewstart"=>info.preview_start=v.parse().ok(),
                "previewend"=>info.preview_end=v.parse().ok(),
                "offset"=>info.offset=v.parse().ok(),
                "aspectratio"=>info.aspect_ratio=v.parse().ok(),
                "forceaspectratio"=>info.force_aspect_ratio=v.parse().ok(),
                "userpe170speed"=>info.use_rpe_170_speed=v.parse().ok(),
                key=>{info.tags.insert(key.into(),serde_yaml::Value::String(v.into()));}
            }
        }
        info
    }
}

fn clean_path(s:&str)->Option<String>{
    let s=s.trim().replace('\\',"/");
    if s.contains([':', '\0']) || s.starts_with('/') {return None;}
    let mut parts=Vec::new();
    for part in s.split('/'){
        if part==".."{return None;}
        if !matches!(part,""|"."){parts.push(part);}
    }
    if parts.is_empty(){return None;}
    Some(parts.join("/"))
}

fn extra_member(files:&Files)->Option<(usize,String)>{
    let preferred=format!("{}extra.json",files.base);
    files.list.iter().find(|(_,path)|path.eq_ignore_ascii_case(&preferred))
        .or_else(||files.list.iter().find(|(_,path)|tail(path).eq_ignore_ascii_case("extra.json")))
        .cloned()
}

/// Collect `/...` shader paths referenced by an extra.json. Malformed extras
/// still get saved verbatim; they simply contribute no effects at runtime.
fn extra_shader_paths(bytes:&[u8])->Vec<String>{
    let bytes=bytes.strip_prefix(&[239,187,191]).unwrap_or(bytes);
    let Ok(value)=serde_json::from_slice::<serde_json::Value>(bytes)else{return Vec::new();};
    let mut paths=Vec::new();
    for effect in value.get("effects").and_then(|v|v.as_array()).into_iter().flatten(){
        let Some(name)=effect.get("shader").and_then(|v|v.as_str())else{continue;};
        let Some(path)=name.strip_prefix('/').and_then(clean_path)else{continue;};
        if !paths.contains(&path){paths.push(path);}
    }
    paths
}

fn shader_member(files:&Files,path:&str)->Option<(usize,String)>{
    let clean=clean_path(path.trim_start_matches('/'))?;
    let preferred=format!("{}{clean}",files.base);
    files.list.iter().find(|(_,name)|name.eq_ignore_ascii_case(&preferred))
        .or_else(||files.list.iter().find(|(_,name)|name.eq_ignore_ascii_case(&clean)))
        .cloned()
}
fn ext(s:&str)->String{s.rsplit_once('.').map(|(_,e)|e.to_ascii_lowercase()).unwrap_or_default()}
fn tail(s:&str)->&str{s.rsplit('/').next().unwrap_or("")}
/// Official `blockAreaList` JSON files are data next to a chart, never the
/// playable chart itself. Exclude them from automatic chart selection.
fn is_sidecar(name:&str)->bool{
    let name=tail(name).to_ascii_lowercase();
    name=="blockarealist.json"||name.ends_with(".blockarealist.json")
}

struct Files{
    list:Vec<(usize,String)>,
    base:String,
}
impl Files{
    fn open<R:Seek+Read>(zip:&mut ZipArchive<R>)->Result<Self,String>{
        if zip.len()>4096{return Err("谱面包条目过多".into());}
        let mut list=Vec::new();
        for i in 0..zip.len(){
            let f=zip.by_index_raw(i).map_err(|_|"无法读取谱面包目录")?;
            if !f.is_file()||f.is_symlink(){continue;}
            let Some(path)=clean_path(f.name()) else {continue};
            if path.len()>1024||path.starts_with("__MACOSX/")||tail(&path).starts_with("._"){continue;}
            list.push((i,path));
        }
        list.sort_by_key(|(_,name)|name.matches('/').count());
        Ok(Self{list,base:String::new()})
    }
    fn info<R:Seek+Read>(&mut self,zip:&mut ZipArchive<R>)->Result<Info,String>{
        for name in ["info.yml","info.yaml","info.txt","info.json"]{
            if let Some((i,path))=self.list.iter().find(|(_,p)|tail(p).eq_ignore_ascii_case(name)){
                self.base=path[..path.len()-name.len()].to_owned();
                let bytes=read_member(zip,*i,512*1024)?;
                let bytes=bytes.strip_prefix(&[239,187,191]).unwrap_or(&bytes);
                if name=="info.txt"{return Ok(Info::plain(&String::from_utf8_lossy(bytes)));}
                return serde_yaml::from_slice(bytes).map_err(|_|"无法读取谱面包内的 info 配置".into());
            }
        }
        Ok(Info::default())
    }
    fn pick(&self,name:&str,extensions:&[&str],what:&str)->Result<(usize,String),String>{
        let chart=what=="谱面";
        if !name.is_empty(){
            let name=clean_path(name).ok_or("谱面包中的路径无效")?;
            let relative=format!("{}{name}",self.base);
            for candidate in [relative.as_str(),&name]{
                if let Some(found)=self.list.iter().find(|(_,p)|p.eq_ignore_ascii_case(candidate)){
                    if chart&&is_sidecar(&found.1){continue;}
                    return Ok(found.clone());
                }
            }
        }
        let mut found=self.list.iter().filter(|(_,path)|{
            !matches!(tail(path).to_ascii_lowercase().as_str(),"info.json"|"extra.json"|"line.json"|"connector.json"|"settings.json")
                && !(chart&&is_sidecar(path))
                && extensions.contains(&ext(path).as_str())
        });
        let Some(first)=found.next() else{return Err(format!("谱面包缺少可用的{what}"));};
        if found.next().is_some(){return Err(format!("找到多个{what}，缺少对应的文件名"));}
        Ok(first.clone())
    }
    /// Select the official block list that belongs to the chosen chart. A
    /// chart-specific `<chart>.blockAreaList.json` wins over a shared file;
    /// multiple candidates are reported instead of choosing arbitrarily.
    fn block_sidecar(&self,chart:&str)->Result<Option<(usize,String)>,String>{
        let dir=chart.rsplit_once('/').map_or("",|(dir,_)|dir);
        let name=tail(chart);
        let stem=name.rsplit_once('.').map_or(name,|(stem,_)|stem);
        let candidates:Vec<_>=self.list.iter().filter(|(_,path)|{
            is_sidecar(path)&&path.rsplit_once('/').map_or("",|(dir,_)|dir)==dir
        }).collect();
        let named=format!("{stem}.blockAreaList.json");
        for expected in [named.as_str(),"blockAreaList.json"]{
            let matches:Vec<_>=candidates.iter().filter(|(_,path)|tail(path).eq_ignore_ascii_case(expected)).collect();
            match matches.len(){
                1=>return Ok(Some((*matches[0]).clone())),
                0=>{}
                _=>return Err(format!("Multiple blockAreaList files match {expected}")),
            }
        }
        match candidates.len(){
            0=>Ok(None),
            1=>Ok(Some(candidates[0].clone())),
            _=>Err("Multiple blockAreaList files found; name the file <chart-name>.blockAreaList.json".into()),
        }
    }
}
fn read_member<R:Read+Seek>(zip:&mut ZipArchive<R>,id:usize,max:u64)->Result<Vec<u8>,String>{
    let mut f=zip.by_index(id).map_err(|_|"不支持此文件的压缩方式")?;
    if f.size()>max||f.size()==0{return Err("谱面包内的文件过大或为空".into());}
    let mut buf=Vec::with_capacity(f.size().min(MIB) as usize);
    (&mut f).take(max+1).read_to_end(&mut buf).map_err(|_|"谱面解压或校验失败")?;
    if buf.len() as u64!=f.size(){return Err("谱面文件解压后长度错误".into());}
    Ok(buf)
}

#[derive(Serialize,Deserialize)]
struct Installed{
    entry:Entry,
    audio:String,
    format:String,
    notes:u32,
    start:f32,
    end:f32,
    offset:f32,
    #[serde(default)] speed_170:bool,
    #[serde(default="crate::data::default_aspect_ratio")] aspect_ratio:f32,
    #[serde(default)] force_aspect_ratio:bool,
    #[serde(default,skip_serializing_if="Option::is_none")] local_key:Option<String>,
}
impl Installed{
    fn song(&self,dir:&Path)->Option<Song>{
        if !MUSIC.contains(&self.audio.as_str())||self.entry.id==0||self.notes==0{return None;}
        let file=|name:&str|{
            let path=dir.join(name);
            path.is_file().then(||path.to_string_lossy().replace('\\',"/"))
        };
        let e=&self.entry;
        let chapter=if self.local_key.is_some(){crate::data::CUSTOM}else{super::CHAPTER};
        Some(Song{
            id:format!("{chapter}.{}",e.id),title:e.name.clone(),composer:e.composer.clone(),illustrator:e.illustrator.clone(),
            chapter:chapter.into(),chapter_label:chapter.into(),
            cover:file("cover.jpg")?,thumb:file("thumb.jpg")?,blur:file("blur.jpg")?,
            audio:file(&format!("track.{}",self.audio))?,preview_start:self.start,preview_end:self.end,
            charts:vec![Chart{difficulty:e.difficulty_label(),level:e.difficulty,charter:e.charter.clone(),
                path:file("chart.dat")?,source:chapter.into(),format:self.format.clone(),notes:self.notes,
                audio:None,cover:None,blur:None,offset:self.offset,speed_170:self.speed_170,
                aspect_ratio:self.aspect_ratio,force_aspect_ratio:self.force_aspect_ratio}],
            variants:vec![],
        })
    }
}

struct Staging(PathBuf);
impl Drop for Staging{
    fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}
}
#[derive(Clone)]
pub struct Depot(PathBuf);
impl Default for Depot{
    fn default()->Self{Self::at("save/phira")}
}
impl Depot {
    pub fn custom()->Self{Self::at("save/charts")}
    pub fn at(root:impl Into<PathBuf>)->Self{Self(root.into())}
    pub fn songs(&self)->Vec<Song>{
        let Ok(dirs)=fs::read_dir(&self.0) else{return Vec::new();};
        let mut songs:Vec<_>=dirs.flatten().filter_map(|dir|{
            let id=dir.file_name().to_str()?.parse::<u32>().ok()?;
            let path=dir.path();
            let manifest=path.join("manifest.json");
            if fs::metadata(&manifest).ok()?.len()>MIB{return None;}
            let mut item:Installed=serde_json::from_slice(&fs::read(manifest).ok()?).ok()?;
            if item.entry.id!=id{return None;}
            item.entry.clean();
            Some((id,item.song(&path)?))
        }).collect();
        songs.sort_by_key(|v|v.0);
        songs.into_iter().map(|(_,s)|s).collect()
    }
    /// Shared by the HTTP reader and the local chart-package regression suite.
    pub fn receive(&self,entry:&Entry,input:impl Read,total:Option<u64>,mut progress:impl FnMut(Progress)->bool)->Result<Song,String>{
        let mut entry=entry.clone();entry.clean();
        if entry.id==0{return Err("谱面 ID 无效".into());}
        fs::create_dir_all(&self.0).map_err(|_|"无法创建 Phira 下载目录")?;
        if self.0.join(entry.id.to_string()).exists(){return Err("此谱面 ID 已存在，请重启后检查已下载列表".into());}
        let work=self.staging()?;
        let temp=work.0.join("package.pez");
        let file=File::create(&temp).map_err(|_|"不能写入下载目录")?;
        http::transfer(input,file,total,&mut progress)?;
        if !progress(Progress::Checking){return Err("已取消下载".into());}
        self.finish(&temp,work,Some(entry),false,&mut progress)
    }
    // The largest chapter charts exceed the ordinary community import limit.
    pub(crate) fn import_room_pack(&self,path:&Path)->Result<Song,String>{
        self.finish(path,self.staging()?,None,true,&mut |_|true)
    }
    fn staging(&self)->Result<Staging,String>{
        fs::create_dir_all(&self.0).map_err(|e|format!("无法创建谱面目录 {}: {e}",self.0.display()))?;
        let path=self.0.join(format!(".part-{}-{}",std::process::id(),SEQUENCE.fetch_add(1,Ordering::Relaxed)));
        fs::create_dir(&path).map_err(|_|"无法创建谱面临时目录")?;
        Ok(Staging(path))
    }
    fn finish(&self,source:&Path,work:Staging,remote:Option<Entry>,room_pack:bool,progress:&mut impl FnMut(Progress)->bool)->Result<Song,String>{
        let mut zip=ZipArchive::new(File::open(source).map_err(|_|"无法读取谱面文件")?)
            .map_err(|_|"这不是有效的 PEZ 或 ZIP 谱面包")?;
        let mut files=Files::open(&mut zip)?;
        let mut info=files.info(&mut zip)?;
        let (chart_idx,chart_name)=files.pick(&info.chart,CHART,"谱面")?;
        if ext(&chart_name)=="pbc"{return Err("此谱面使用 PBC 二进制格式，暂不支持".into());}
        let buf=read_member(&mut zip,chart_idx,if room_pack{80*MIB}else{40*MIB})?;
        if remote.is_none()&&!room_pack{info.include_rpe(&buf);}
        let (audio_idx,audio_name)=files.pick(&info.music,MUSIC,"音频")?;
        let cover_idx=if remote.is_none()&&!files.list.iter().any(|(_,path)|ART.contains(&ext(path).as_str())){
            None
        }else{Some(files.pick(&info.illustration,ART,"曲绘")?.0)};
        let sidecar=if crate::play::needs_block_sidecar(&buf){files.block_sidecar(&chart_name)?}else{None};
        let block_bytes=sidecar.as_ref().map(|(i,_)|read_member(&mut zip,*i,64*MIB)).transpose()?;
        let offset=info.offset.filter(|v|v.is_finite() && v.abs()<600.).unwrap_or_default();
        let speed_170=info.use_rpe_170_speed.unwrap_or_default();
        let aspect_ratio=info.aspect();
        let force_aspect_ratio=info.force_aspect();
        let (mut entry,local_key)=if let Some(entry)=remote{(entry,None)}else{
            let (entry,key)=info.local_entry(&mut zip,&chart_name,chart_idx,audio_idx,sidecar.as_ref().map(|s|s.0),source)?;
            (entry,Some(key))
        };
        let dest=self.0.join(entry.id.to_string());
        if dest.exists() {
            if local_key.is_some()
                && let Ok(bytes)=fs::read(dest.join("manifest.json"))
                && let Ok(installed)=serde_json::from_slice::<Installed>(&bytes)
                && installed.local_key==local_key
                && let Some(song)=installed.song(&dest){return Ok(song);}
            return Err("谱面编号已存在，已保留原文件".into());
        }
        let play=Play::with_blocks(&buf,block_bytes.as_ref().zip(sidecar.as_ref()).map(|(bytes,(_,name))|(bytes.as_slice(),name.as_str())),offset,speed_170)?;
        let notes=play.stats().total;
        if !play.end_time().is_finite()||play.end_time()>4.*3600.||notes==0||notes>500_000{
            return Err("谱面时长或音符数异常".into());
        }
        drop(play);
        let format=if buf.windows(9).any(|w|w==b"\"BPMList\"")||buf.windows(6).any(|w|w==b"\"META\""){"RPE"}
            else if buf.contains(&b'{'){"PGR"}else{"PEC"};
        let save=|name:&str,data:&[u8]|fs::write(work.0.join(name),data).map_err(|_|"写入谱面失败，请检查磁盘空间");
        save("chart.dat",&buf)?;
        if let Some(bytes)=&block_bytes{save("blockAreaList.json",bytes)?;}
        drop(buf);
        if let Some((idx,_))=extra_member(&files)
            && let Ok(extra)=read_member(&mut zip,idx,MIB){
            for path in extra_shader_paths(&extra){
                if let Some((idx,_))=shader_member(&files,&path)
                    && let Ok(source)=read_member(&mut zip,idx,512*1024){
                    let target=work.0.join("fx").join(&path);
                    if let Some(parent)=target.parent(){
                        fs::create_dir_all(parent).map_err(|_|"无法创建特效目录")?;
                    }
                    fs::write(&target,source).map_err(|_|"无法保存 Phira 特效着色器")?;
                }
            }
            save("extra.json",&extra)?;
        }
        let audio=ext(&audio_name);
        if !MUSIC.contains(&audio.as_str()){return Err("不支持此音频格式".into());}
        let track=format!("track.{audio}");
        {
            let mut f=zip.by_index(audio_idx).map_err(|_|"无法打开曲目音频")?;
            let size=f.size();
            if size>160*MIB||size==0{return Err("音频过大或为空".into());}
            let mut out=File::create(work.0.join(&track)).map_err(|_|"无法保存音频")?;
            let len=std::io::copy(&mut (&mut f).take(size+1),&mut out).map_err(|_|"保存音频或校验失败")?;
            if len!=size{return Err("音频文件不完整".into());}
        }
        let length={
            let f=File::open(work.0.join(&track)).map_err(|_|"无法读取音频")?;
            let mut src=Decoder::try_from(f).map_err(|_|"不支持此谱面的音频编码")?;
            if src.next().is_none(){return Err("音频解码失败".into());}
            src.total_duration().map(|v|v.as_secs_f32()).unwrap_or(14400.)
        };
        if !progress(Progress::Preparing){return Err("已取消下载".into());}
        let art=if let Some(i)=cover_idx {picture(&read_member(&mut zip,i,32*MIB)?)?}
            else{DynamicImage::new_rgb8(16,9)};
        drop(zip);
        if source==work.0.join("package.pez"){fs::remove_file(source).map_err(|_|"无法清理临时文件")?;}
        save("cover.jpg",&jpeg(&art,2048,1536)?)?;
        let small=art.resize(512,288,FilterType::Triangle);
        save("thumb.jpg",&jpeg(&small,512,288)?)?;
        let blur=small.resize(256,144,FilterType::Triangle).blur(5.2);
        save("blur.jpg",&jpeg(&blur,256,144)?)?;
        let start=info.preview_start.filter(|v|v.is_finite()&&*v>=0.&&*v+0.25<length).unwrap_or_default();
        let end=info.preview_end.filter(|v|v.is_finite()&&*v>start+0.2).unwrap_or(start+20.).min(length);
        entry.file.clear();
        entry.illustration.clear();
        let record=Installed{entry,audio,format:format.into(),notes,start,end,offset,speed_170,aspect_ratio,force_aspect_ratio,local_key};
        save("manifest.json",&serde_json::to_vec_pretty(&record).map_err(|_|"无法写入谱面索引")?)?;
        if !progress(Progress::Preparing){return Err("已取消下载".into());}
        crate::mobile::publish_dir(&work.0,&dest).map_err(|e|format!("无法安装谱面  {e}"))?;
        record.song(&dest).ok_or_else(||"安装后的谱面文件不完整".into())
    }
}

