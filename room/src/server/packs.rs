//! A server mounts a v1 complete pack or v2 chapter archives. Only the
//! selected chart, its exact audio and optional noise sidecar leave the pack.
use super::*;
use sha2::{Digest,Sha256};
use std::{fs::{self,File},collections::HashSet,path::PathBuf,io::{Read,Seek,Write}};
use serde_json::json;
use zip::{ZipArchive,ZipWriter,CompressionMethod,write::SimpleFileOptions};
use tempfile::NamedTempFile;

#[derive(Deserialize)]
struct Song{
    id:String,title:String,composer:String,audio:String,charts:Vec<Chart>,
    #[serde(default)] variants:Vec<Variant>,
}
#[derive(Deserialize)]
struct Variant{audio:String,charts:Vec<Chart>}
#[derive(Deserialize)]
struct Legacy{id:String,chart:Chart}
#[derive(Deserialize,Default)]
#[serde(default)]
struct Extra{songs:Vec<Song>,legacy:Vec<Legacy>}
#[derive(Deserialize,Clone,Default)]
#[serde(default)]
struct Chart{
    difficulty:String,level:f32,charter:String,path:String,audio:Option<String>,source:String,
    offset:f32,speed_170:bool,aspect_ratio:Option<f32>,force_aspect_ratio:bool,
}
#[derive(Clone)]
pub(super) struct Entry{
    pub pick:Pick,
    archive:PathBuf,
    chart:Chart,
    track:String,
    blocks:Option<String>,
}
fn invalid()->io::Error{io::Error::other("谱面引用无效或超出大小限制")}
fn member(z:&mut ZipArchive<File>,path:&str,limit:u64)->io::Result<u64>{
    if !path.starts_with("assets/")||path.contains([':', '\\','\0'])||path.split('/').any(|part|matches!(part,"."|".."|"")){return Err(invalid());}
    let f=z.by_name(path)?;
    if !f.is_file()||f.is_symlink()||f.size()==0||f.size()>limit{return Err(invalid());}
    Ok(f.size())
}
fn read<T:serde::de::DeserializeOwned>(z:&mut ZipArchive<File>,name:&str)->io::Result<T>{
    let f=z.by_name(name)?;
    if f.size()>12*1024*1024{return Err(invalid());}
    serde_json::from_reader(f.take(12*1024*1024+1)).map_err(io::Error::other)
}
fn extension(p:&str)->&str{p.rsplit_once('.').map_or("",|(_,ext)|ext)}
impl Entry{
    pub fn matches(&self,source:&Source)->bool{
        match (&self.pick.source,source){
            (Source::Pack{song:a,chart:b,branch:c,..},Source::Pack{song,chart,branch,..}|Source::Local{song,chart,branch})=>
                a==song&&b==chart&&c==branch,
            _=>false,
        }
    }
    pub fn materialize(&self,scratch:&Path)->io::Result<Package>{
        let mut input=ZipArchive::new(File::open(&self.archive)?)?;
        let mut tmp=NamedTempFile::new_in(scratch)?;
        let mut zip=ZipWriter::new(tmp.as_file_mut());
        let opt=SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let c=&self.chart;
        let track=format!("track.{}",extension(&self.track));
        let chart=if extension(&c.path)=="pec"{"chart.pec"}else{"chart.json"};
        let info=json!({"name":self.pick.title,"composer":self.pick.composer,"level":self.pick.difficulty,
            "difficulty":self.pick.level,"charter":c.charter,"offset":c.offset,"useRpe170Speed":c.speed_170,
            "aspectRatio":c.aspect_ratio.unwrap_or(16./9.),"forceAspectRatio":c.force_aspect_ratio,
            "chart":chart,"music":track});
        zip.start_file("info.json",opt)?;
        zip.write_all(info.to_string().as_bytes())?;
        let mut hash=Sha256::new();
        hash.update(b"opphilon-gameplay-1");
        hash.update(c.offset.to_le_bytes());
        hash.update(c.aspect_ratio.unwrap_or(16./9.).to_le_bytes());
        hash.update([c.speed_170 as u8,c.force_aspect_ratio as u8]);
        let mut buf=vec![0;65536];
        let mut total=0;
        for (name,path) in [(chart,Some(&c.path)),("blockAreaList.json",self.blocks.as_ref()),(track.as_str(),Some(&self.track))]{
            let Some(path)=path else{hash.update(0u64.to_le_bytes());continue;};
            let n=member(&mut input,path,MAX_PACKAGE-total)?;
            hash.update(n.to_le_bytes());
            let mut f=input.by_name(path)?;
            zip.start_file(name,opt)?;
            let mut used=0;
            loop{
                let count=f.read(&mut buf)?;
                if count==0{break;}
                used+=count as u64;
                if used>n{return Err(invalid());}
                hash.update(&buf[..count]);
                zip.write_all(&buf[..count])?;
            }
            if used!=n{return Err(invalid());}
            total+=used;
        }
        zip.finish()?;
        let mut pick=self.pick.clone();
        pick.bytes=tmp.as_file().metadata()?.len();
        if pick.bytes>MAX_PACKAGE{return Err(invalid());}
        pick.fingerprint=format!("{:x}",hash.finalize());
        tmp.as_file_mut().rewind()?;
        if let Source::Pack{hash,..}=&mut pick.source{*hash=catalog::digest(tmp.as_file_mut())?;}
        let path=tmp.into_temp_path();
        Ok(Package{pick,path:path.to_path_buf(),preview:None,_temp:Some(path)})
    }
}
fn scan(path:&Path,out:&mut Vec<Entry>,seen:&mut HashSet<(String,String,Option<u8>)>)->io::Result<()>{
    let mut zip=ZipArchive::new(File::open(path)?)?;
    let manifest:serde_json::Value=read(&mut zip,"assetspack.json")?;
    if !matches!(manifest["format"].as_u64().unwrap_or(1),1|2){return Err(invalid());}
    let mut songs:Vec<Song>=read(&mut zip,"assets/catalog.json")?;
    if zip.index_for_name("assets/extra/catalog.json").is_some(){
        let extra:Extra=read(&mut zip,"assets/extra/catalog.json")?;
        songs.extend(extra.songs);
        for add in extra.legacy{
            if let Some(s)=songs.iter_mut().find(|s|s.id==add.id){s.charts.push(add.chart);}
        }
    }
    for song in songs{
        if song.id=="Introduction"{continue;}
        let mut add=|chart:Chart,audio:&str,branch:Option<u8>|->io::Result<()>{
            let track=chart.audio.as_deref().unwrap_or(audio).to_string();
            if !matches!(extension(&track),"wav"|"ogg"|"mp3"|"flac"|"aac"|"mp4"|"m4a")
                ||!matches!(extension(&chart.path),"json"|"pec"|"rpe"|"pgr"){return Err(invalid());}
            let bytes=member(&mut zip,&chart.path,80<<20)?+member(&mut zip,&track,160<<20)?;
            let stem=chart.path.rsplit_once('.').unwrap().0;
            let base=chart.path.rsplit_once('/').unwrap().0;
            let blocks=[format!("{stem}.blockAreaList.json"),format!("{base}/blockAreaList.json")]
                .into_iter().find(|p|zip.index_for_name(p).is_some());
            let bytes=bytes+if let Some(file)=&blocks{member(&mut zip,file,64<<20)?}else{0};
            let key=if chart.source=="LY"{"LY".into()}else{chart.difficulty.clone()};
            let pick=Pick{source:Source::Pack{song:song.id.clone(),chart:key.clone(),branch,hash:String::new()},
                title:song.title.clone(),composer:song.composer.clone(),difficulty:chart.difficulty.clone(),level:chart.level,
                bytes,fingerprint:String::new()};
            if pick.valid()&&seen.insert((song.id.clone(),key,branch)){
                out.push(Entry{pick,archive:path.into(),chart,track,blocks});
            }
            Ok(())
        };
        for c in song.charts{add(c,&song.audio,None)?;}
        for (i,v) in song.variants.into_iter().take(6).enumerate(){
            for c in v.charts{add(c,&v.audio,Some(i as u8))?;}
        }
    }
    Ok(())
}
pub(super) fn index(root:&Path)->io::Result<Vec<Entry>>{
    if !root.exists(){return Ok(vec![]);}
    let mut files=if root.is_file(){vec![root.to_owned()]}else{
        fs::read_dir(root)?.flatten().filter(|e|e.file_type().is_ok_and(|f|f.is_file())).map(|e|e.path())
            .filter(|p|p.extension().is_some_and(|s|s.eq_ignore_ascii_case("zip"))).collect()
    };
    files.sort();
    let mut out=vec![];let mut seen=HashSet::new();
    for path in files{
        scan(&path,&mut out,&mut seen).map_err(|e|io::Error::other(format!("{}  {e}",path.display())))?;
        if out.len()>4096{return Err(io::Error::other("AssetsPack 难度条目过多"));}
    }
    Ok(out)
}
