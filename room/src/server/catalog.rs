//! The operator library and the room relay use different namespaces.
//! Never extract filenames from incoming archives to server paths.
use crate::*;
use std::{fs::{self,File},io::{self,Read,Write},path::{Path,PathBuf},sync::Arc};
use sha2::{Sha256,Digest};
use tempfile::{NamedTempFile,TempPath};
use zip::{ZipArchive,ZipWriter,write::SimpleFileOptions,CompressionMethod};

pub(super) struct Package{
    pub pick:Pick,
    pub path:PathBuf,
    pub preview:Option<Vec<u8>>,
    pub(super) _temp:Option<TempPath>,
}
pub(super) fn digest(reader:&mut impl Read)->io::Result<String>{
    let mut h=Sha256::new();
    io::copy(reader,&mut h)?;
    Ok(format!("{:x}",h.finalize()))
}
fn allowed(name:&str)->bool{
    matches!(name,"info.json"|"chart.json"|"chart.pec"|"cover.jpg"|"thumb.jpg"|"blockAreaList.json"|"extra.json"
        |"track.wav"|"track.ogg"|"track.mp3"|"track.flac"|"track.mp4"|"track.m4a"|"track.aac")
}
fn inspect(path:&Path,relay:bool)->io::Result<(serde_yaml::Value,Option<Vec<u8>>)>{
    let err=||io::Error::new(io::ErrorKind::InvalidData,"谱面包包含无效文件");
    let mut zip=ZipArchive::new(File::open(path)?)?;
    if zip.file_names().any(|n|n=="assetspack.json"){return Err(io::Error::other("AssetsPack 请放进 AssetsPacks 或使用 --assets 挂载"));}
    if zip.len()>if relay{8}else{4096}{return Err(err());}
    let mut expanded=0u64;
    let mut info=serde_yaml::Value::Null;
    let mut cover=None;
    let mut seen=std::collections::HashSet::new();
    let mut tracks=0;
    let mut charts=0;
    for i in 0..zip.len(){
        let mut f=zip.by_index(i)?;
        if f.enclosed_name().is_none()||f.is_symlink()||f.name().contains([':', '\\', '\0']){return Err(err());}
        if f.is_dir(){continue;}
        expanded=expanded.checked_add(f.size()).ok_or_else(err)?;
        if expanded>MAX_PACKAGE*2||f.name().len()>1024{return Err(err());}
        let base=f.name().rsplit('/').next().unwrap_or("").to_lowercase();
        if relay{
            if !allowed(f.name())||!seen.insert(f.name().to_owned())||f.size()==0||f.compression()!=CompressionMethod::Stored{return Err(err());}
            if f.name().starts_with("track."){tracks+=1;}
            if f.name().starts_with("chart."){charts+=1;}
        }
        if matches!(base.as_str(),"info.yml"|"info.yaml"|"info.txt"|"info.json")&&f.size()<=524288{
            let mut bytes=Vec::new();
            (&mut f).take(524289).read_to_end(&mut bytes)?;
            if !relay {
                info=serde_yaml::from_slice(&bytes).unwrap_or_default();
            }else{
                let _:serde_json::Value=serde_json::from_slice(&bytes).map_err(|_|err())?;
            }
        }
        if (base=="thumb.jpg"||cover.is_none()&&matches!(base.as_str(),"cover.jpg"|"cover.png"|"illustration.jpg"))&&f.size()<=1024*1024 {
            let mut buf=Vec::new();
            (&mut f).take(1024*1024+1).read_to_end(&mut buf)?;
            if buf.len()<=1024*1024 {cover=Some(buf);}
        }
    }
    if relay&&(tracks!=1||charts!=1||!seen.contains("info.json")){return Err(err());}
    Ok((info,cover))
}
pub(super) fn temporary(path:TempPath,pick:Pick)->io::Result<Package>{
    let (_,preview)=inspect(&path,true)?;
    Ok(Package{path:path.to_path_buf(),pick,preview,_temp:Some(path)})
}
fn permanent(path:PathBuf,temp:Option<TempPath>)->io::Result<Package>{
    let mut file=File::open(&path)?;
    let bytes=file.metadata()?.len();
    if !(1..=MAX_PACKAGE).contains(&bytes){return Err(io::Error::other("谱面包大小不符"));}
    let hash=digest(&mut file)?;
    let (meta,preview)=inspect(&path,false)?;
    let field=|name:&str|meta[name].as_str().unwrap_or("").trim().chars().filter(|c|!c.is_control()).take(96).collect::<String>();
    let mut title=field("name");
    if title.is_empty(){title=path.file_stem().unwrap_or_default().to_string_lossy().into_owned();}
    let label=field("level");
    let difficulty=label.split([' ','.']).next().filter(|s|!s.is_empty()).unwrap_or("SP").to_owned();
    let level=meta["difficulty"].as_f64().map(|v|v as f32)
        .or_else(||label.split(|c:char|!c.is_ascii_digit()&&c!='.').find_map(|s|s.parse().ok())).unwrap_or(0.);
    let pick=Pick{source:Source::Server(hash),title,composer:field("composer"),difficulty,level,bytes,fingerprint:String::new()};
    if !pick.valid(){return Err(io::Error::other("谱面信息有误"));}
    Ok(Package{pick,path,preview,_temp:temp})
}
pub(super) fn load(root:&Path,scratch:&Path)->io::Result<Vec<Arc<Package>>>{
    let mut out=vec![Arc::new(exercise(false,scratch)?),Arc::new(exercise(true,scratch)?)];
    if !root.exists(){return Ok(out);}
    let mut paths=fs::read_dir(root)?.flatten().filter_map(|e|{
        let p=e.path();
        (e.file_type().ok()?.is_file()&&p.extension()?.to_str().is_some_and(|s|s.eq_ignore_ascii_case("pez")||s.eq_ignore_ascii_case("zip"))).then_some(p)
    }).collect::<Vec<_>>();
    paths.sort();
    for path in paths{
        if out.len()>=512{break;}
        match permanent(path.clone(),None){
            Ok(package)=>if !out.iter().any(|p|p.pick.source==package.pick.source){out.push(Arc::new(package));},
            Err(e)=>eprintln!("跳过 {}  {e}",path.display()),
        }
    }
    Ok(out)
}

// Two short timing drills. The only audio is an unpitched metronome tick.
// No game asset, private chart, network or source checkout is required.
fn exercise(fast:bool,scratch:&Path)->io::Result<Package>{
    use serde_json::json;
    let (name,label,level,bpm,beats)=if fast{("交替练习","HD",7,150u32,48u32)}else{("四拍热身","EZ",2,120,24)};
    let mut notes=vec![];
    for beat in 4..beats-4{
        let x=if fast{[-3.,3.,-1.8,1.8][beat as usize%4]}else{[-2.8,-1.4,1.4,2.8][beat as usize%4]};
        notes.push(json!({"type":1,"time":beat*32,"positionX":x,"speed":1.0}));
        if fast&&beat%4>=2{notes.push(json!({"type":1,"time":beat*32+16,"positionX":-x,"speed":1.0}));}
    }
    let chart=json!({"formatVersion":3,"judgeLineList":[{"bpm":bpm,"notesAbove":notes,
        "judgeLineMoveEvents":[{"startTime":0,"endTime":99999,"start":0.5,"end":0.5,"start2":0.34,"end2":0.34}],
        "speedEvents":[{"startTime":0,"endTime":99999,"value":1.0}]}]});
    let info=json!({"name":name,"level":label,"difficulty":level,"composer":format!("OpPhilon   /   {bpm} BPM"),
        "chart":"chart.json","music":"track.wav","charter":"OpPhilon","previewStart":0.0,"previewEnd":6.0});
    let hz=16_000u32;
    let step=hz*60/bpm;
    let size=step*beats*2;
    let mut wav=b"RIFF".to_vec();
    wav.extend((size+36).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(hz.to_le_bytes());wav.extend((hz*2).to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");wav.extend(size.to_le_bytes());
    for i in 0..step*beats{
        let phase=(i%step) as i32;
        let amp=if i/step%4==0{124}else{83};
        let sample=if phase<96{(96-phase)*amp*if phase%12<6{1}else{-1}}else{0};
        wav.extend((sample as i16).to_le_bytes());
    }
    let mut temp=NamedTempFile::new_in(scratch)?;
    let mut zip=ZipWriter::new(temp.as_file_mut());
    for (name,bytes) in [("info.json",info.to_string().into_bytes()),("chart.json",chart.to_string().into_bytes()),("track.wav",wav)]{
        zip.start_file(name,SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).last_modified_time(zip::DateTime::default()))?;
        zip.write_all(&bytes)?;
    }
    zip.finish()?;
    let temp=temp.into_temp_path();
    permanent(temp.to_path_buf(),Some(temp))
}
