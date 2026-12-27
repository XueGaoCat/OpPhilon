use super::*;
use crate::{data::{Chapter,Data,Profile},play::Play};
use std::{fs,io::{Cursor,Write},path::{Path,PathBuf}};
use zip::{ZipWriter,write::SimpleFileOptions};

struct TestRoot(PathBuf);
impl TestRoot{
    fn new()->Self{
        let n=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let p=Path::new("target").join(format!("phira-test-{}-{n}",std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}
impl Drop for TestRoot {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
fn entry(id:u32)->Entry{Entry{id,name:"Test".into(),level:"IN Lv.12".into(),difficulty:12.6,..Default::default()}}

#[test]
fn lookup_accepts_names_ids_and_public_links(){
    let id=|s:&str|Query{text:s.into(),..Default::default()}.id();
    for t in [" 34 ","#34","https://phira.moe/chart/34?ref=x","phira.moe/chart/34/","https://api.phira.cn/chart/34"]{
        assert_eq!(id(t),Ok(Some(34)));
    }
    assert_eq!(id("No. 34"),Ok(None));
    for t in ["#0","0","#x","https://unrelated.example/chart/10","https://phira.moe/user/34"]{assert!(id(t).is_err());}
}

fn sample_with(info:&str,extras:&[(&str,&[u8])])->Vec<u8>{
    let mut zip=ZipWriter::new(Cursor::new(Vec::new()));
    let mut add=|name:&str,b:&[u8]|{
        zip.start_file(name,SimpleFileOptions::default()).unwrap();
        zip.write_all(b).unwrap();
    };
    add("pack/info.yml",info.as_bytes());
    add("pack/res/test.pec",b"150\nbp 0 120\ncv 0 0 7\nn1 0 1 0 1 0\nn3 0 2 0 0 1\n");
    let data=vec![0;16000];
    let mut wav=b"RIFF".to_vec();wav.extend(16036u32.to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(8000u32.to_le_bytes());wav.extend(16000u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");wav.extend(16000u32.to_le_bytes());wav.extend(data);
    add("pack/res/audio.wav",&wav);
    let picture=image::DynamicImage::new_rgb8(32,16);
    add("pack/res/背景.jpg",&package::jpeg(&picture,32,16).unwrap());
    add("pack/ignore.json",b"bad");
    add("../escape.txt",b"ignored");
    for (name,bytes) in extras{add(name,bytes);}
    zip.finish().unwrap().into_inner()
}
fn sample(info:&str)->Vec<u8>{sample_with(info,&[])}
const INFO:&str="chart: res/test.pec\nillustration: res/背景.jpg\nmusic: res/audio.wav\npreviewStart: 0.12\npreviewEnd: 0.77\noffset: 0.025\n";
#[test]
fn loose_phira_package_keeps_extra_and_shader_files(){
    let temp=TestRoot::new();
    let depot=Depot::at(temp.0.join("local"));
    let input=temp.0.join("input");
    fs::create_dir_all(input.join("fx")).unwrap();
    let extra=br#"{"bpm":120,"effects":[{"start":[0,0,1],"end":[1,0,1],"shader":"/fx/test.glsl"}]}"#;
    let shader=b"void main(){gl_FragColor=vec4(1.0);}";
    let mut zip=zip::ZipArchive::new(Cursor::new(sample_with(INFO,&[
        ("pack/extra.json",extra),("pack/fx/test.glsl",shader)
    ]))).unwrap();
    for (src,dst) in [
        ("pack/res/test.pec",input.join("demo.pec")),
        ("pack/res/audio.wav",input.join("demo.wav")),
        ("pack/extra.json",input.join("extra.json")),
        ("pack/fx/test.glsl",input.join("fx/test.glsl")),
    ]{
        std::io::copy(&mut zip.by_name(src).unwrap(),&mut fs::File::create(dst).unwrap()).unwrap();
    }
    fs::write(input.join("info.txt"),"Name: Local FX\nSong: demo.wav\nLevel: SP Lv.?\n").unwrap();
    let song=depot.import_chart(&input.join("demo.pec")).unwrap();
    let chart=Path::new(&song.charts[0].path);
    assert!(chart.parent().unwrap().join("extra.json").is_file());
    let play=Play::load_file(&song.charts[0].path,0.,false).unwrap();
    assert_eq!(play.chart_effects().effects.len(),1);
}

#[test]
fn custom_archive_uses_metadata_and_survives_rename(){
    let temp=TestRoot::new();
    let depot=Depot::at(temp.0.join("local"));
    let path=temp.0.join("example.pez");
    let yaml=format!("{INFO}name: 星轨\ncomposer: Radius\ncharter: Zebra\nlevel: IN Lv.12.7\nillustrator: Magpie\n");
    fs::write(&path,sample(&yaml)).unwrap();
    let first=depot.import_chart(&path).unwrap();
    assert_eq!(first.title,"星轨");
    assert_eq!(first.chapter,"Custom");
    assert!(first.id.starts_with("Custom."));
    assert_eq!(first.charts[0].key_name(),"Custom");
    assert_eq!(first.charts[0].difficulty,"IN");
    assert_eq!(first.charts[0].level,12.7);
    assert_eq!(first.charts[0].format,"PEC");
    assert_eq!(first.charts[0].offset,0.025);
    assert_eq!(first.charts[0].notes,1);
    let other=temp.0.join("renamed.ZIP");
    fs::rename(path,&other).unwrap();
    assert_eq!(depot.import_chart(&other).unwrap().id,first.id);
    fs::remove_file(other).unwrap();
    let reopened=depot.songs();
    assert_eq!(reopened.len(),1);
    assert_eq!(reopened[0].key(0),first.key(0));
    assert!(Play::load_file(&reopened[0].charts[0].path,0.,false).is_ok());
    assert!(!temp.0.join("escape.txt").exists());
}

#[test]
fn phira_aspect_ratio_and_shader_effects_survive_import(){
    let temp=TestRoot::new();
    let depot=Depot::at(temp.0.join("charts"));
    let yaml=format!("{INFO}name: FX\ncomposer: A\ncharter: B\naspectRatio: 1.3333333\nforceAspectRatio: true\n");
    let extra=br#"{"bpm":120,"effects":[{"start":[0,0,1],"end":[1,0,1],"shader":"/fx/test.glsl"}]}"#;
    let shader=b"void main(){gl_FragColor=vec4(1.0);}";
    let data=sample_with(&yaml,&[("pack/extra.json",extra),("pack/fx/test.glsl",shader)]);
    let installed=depot.receive(&entry(51),&data[..],None,|_|true).unwrap();
    assert!((installed.charts[0].aspect_ratio-4./3.).abs()<1e-5);
    assert!(installed.charts[0].force_aspect_ratio);
    let dir=temp.0.join("charts/51");
    assert!(dir.join("extra.json").is_file());
    assert!(dir.join("fx/fx/test.glsl").is_file());
    let play=Play::load_file(&installed.charts[0].path,0.,false).unwrap();
    assert_eq!(play.chart_effects().effects.len(),1);
}

#[test]
fn loose_pec_pairs_audio_without_a_cover_and_rejects_outside_files(){
    let temp=TestRoot::new();
    let depot=Depot::at(temp.0.join("local"));
    let input=temp.0.join("input");
    fs::create_dir(&input).unwrap();
    let chart=input.join("demo.pec");
    let mut zip=zip::ZipArchive::new(Cursor::new(sample(INFO))).unwrap();
    for (src,dst) in [("pack/res/test.pec",chart.clone()),("pack/res/audio.wav",temp.0.join("test.wav"))]{
        std::io::copy(&mut zip.by_name(src).unwrap(),&mut fs::File::create(dst).unwrap()).unwrap();
    }
    assert!(depot.import_chart(&chart).is_err());
    fs::write(input.join("info.txt"),"Song: ../test.wav").unwrap();
    assert!(depot.import_chart(&chart).is_err());
    assert_eq!(fs::read_dir(temp.0.join("local")).unwrap().count(),0);
    fs::write(input.join("info.txt"),"Name: Local\nSong: demo.wav\nLevel: SP Lv.?").unwrap();
    fs::copy(temp.0.join("test.wav"),input.join("demo.wav")).unwrap();
    let song=depot.import_chart(&chart).unwrap();
    assert_eq!(song.title,"Local");
    assert_eq!(song.charts[0].difficulty,"SP");
    assert!(song.charts[0].level==0.);
    assert!(Path::new(&song.cover).is_file());
    assert_eq!(fs::read(&chart).unwrap(),fs::read(&song.charts[0].path).unwrap());
}
#[test]
fn nested_package_reopens_and_scores_separately(){
    let tmp=TestRoot::new();
    let depot=Depot::at(tmp.0.join("charts"));
    let data=sample(INFO);
    let e=entry(47);
    let installed=depot.receive(&e,&data[..],None,|_|true).unwrap();
    assert_eq!(installed.id,"Phira.47");
    assert_eq!((installed.preview_start,installed.preview_end),(0.12,0.77));
    assert!(!tmp.0.join("escape.txt").exists());
    assert!(depot.receive(&e,&data[..],None,|_|true).is_err());
    let reopened=Depot::at(tmp.0.join("charts")).songs();
    assert_eq!(reopened.len(),1);
    let chart=&reopened[0].charts[0];
    let mut play=Play::with_options(&fs::read(&chart.path).unwrap(),chart.offset,chart.speed_170).unwrap();
    assert_eq!(play.stats().total,1);
    assert!(play.update(0.51,true).is_empty());
    assert_eq!(play.update(0.53,true),vec![0]);
    // Public builds have no developer catalog. Keep a local song with the
    // same title and difficulty to exercise score isolation in a clean clone.
    let mut local=installed.clone();
    local.id="Local.0".into();
    local.chapter="Single".into();
    local.charts[0].source.clear();
    let chapter=|image:&str,members|Chapter{
        name:image.into(),subtitle:String::new(),image:image.into(),members
    };
    let mut db=Data{
        songs:vec![local],chapters:vec![chapter("AllSong",vec![0]),chapter(CHAPTER,vec![])],
        files:vec![],tips:vec![],credits:vec![],avatars:vec![],licenses:String::new(),original_songs:1,
    };
    let count=db.chapters[0].members.len();
    let p=db.phira();
    let i=db.add_phira(installed.clone());
    assert_eq!(db.add_phira(installed),i);
    assert_eq!(db.chapters[p].members,vec![i]);
    assert_eq!(db.chapters[0].members.len(),count);
    assert!(!db.chapters[0].members.contains(&i));
    let mut cfg=Profile::default();
    cfg.record(&db.songs[i],0,play.stats());
    assert_eq!(cfg.rks(&db.songs),0.);
    assert_eq!(cfg.best(&db.songs[0],0).score,0);
    assert_eq!(cfg.best(&db.songs[i],0).score,1_000_000);
}

#[test]
fn packages_keep_and_load_official_block_sidecars(){
    let tmp=TestRoot::new();
    let depot=Depot::at(tmp.0.join("charts"));
    let mut zip=ZipWriter::new(Cursor::new(Vec::new()));
    let mut add=|name:&str,b:&[u8]|{
        zip.start_file(name,SimpleFileOptions::default()).unwrap();
        zip.write_all(b).unwrap();
    };
    add("pack/info.yml",b"music: res/audio.wav\nillustration: res/art.jpg\noffset: 0.025\n");
    add("pack/res/chart.json",&serde_json::to_vec(&serde_json::json!({
        "META":{"RPEVersion":160,"offset":0},
        "BPMList":[{"bpm":120,"startTime":[0,0,1]}],
        "judgeLineList":[{"eventLayers":[{}],"notes":[{"type":1,"startTime":[0,0,1]}]}]
    })).unwrap());
    add("pack/res/chart.blockAreaList.json",&serde_json::to_vec(&serde_json::json!({
        "BlockAreaList":[{
            "topRightPercentage":{"x":0.6,"y":0.6},
            "bottomLeftPercentage":{"x":0.4,"y":0.4},
            "appearTime":0.0,"enableTime":0.0,"disableTime":100.0,"disappearTime":100.0
        }]
    })).unwrap());
    let data=vec![0;16000];
    let mut wav=b"RIFF".to_vec();wav.extend(16036u32.to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(8000u32.to_le_bytes());wav.extend(16000u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");wav.extend(16000u32.to_le_bytes());wav.extend(data);
    add("pack/res/audio.wav",&wav);
    let picture=image::DynamicImage::new_rgb8(32,16);
    add("pack/res/art.jpg",&package::jpeg(&picture,32,16).unwrap());
    let bytes=zip.finish().unwrap().into_inner();
    let song=depot.receive(&entry(48),&bytes[..],None,|_|true).unwrap();
    let chart=&song.charts[0];
    assert!(Path::new(&chart.path).with_file_name("blockAreaList.json").is_file());
    let play=Play::load_file(&chart.path,chart.offset,chart.speed_170).unwrap();
    assert_eq!(play.stats().total,1);
    assert!(play.has_noise(),"official block sidecar was not loaded with the downloaded chart");
    let _=tmp;
}

#[test]
fn interrupted_and_invalid_packages_leave_no_partial_chart(){
    let tmp=TestRoot::new();
    let depot=Depot::at(tmp.0.clone());
    let e=entry(99);
    let b=sample(INFO);
    let bad=sample("chart: ../escape.txt\n");
    let cases:[(&[u8],Option<u64>,u8);6]=[
        (b"not a zip",None,0),(&bad,None,0),(&b,Some(999999999),0),
        (&b,Some(b.len() as u64+1),0),(&b,None,1),(&b,None,2)
    ];
    for (data,total,stage) in cases{
        assert!(depot.receive(&e,data,total,|p|!matches!((p,stage),
            (Progress::Receiving(..),1)|(Progress::Preparing,2))).is_err());
        assert_eq!(fs::read_dir(&tmp.0).unwrap().count(),0);
    }
}
#[test]
#[ignore="Local chart pack compatibility"]
fn provided_zip_roundtrip(){
    let tmp=TestRoot::new();
    let depot=Depot::at(&tmp.0);
    let mut count=0;
    let mut notes=0;
    let mut failed=vec![];
    for dir in ["SP","DL","LY"]{
        for item in fs::read_dir(Path::new("D:/Charts").join(dir)).unwrap().flatten(){
            let path=item.path();
            if path.extension().and_then(|v|v.to_str())!=Some("zip"){continue;}
            count+=1;
            let e=entry(count);
            let file=fs::File::open(&path).unwrap();
            let total=file.metadata().unwrap().len();
            match depot.receive(&e,file,Some(total),|_|true) {
                Ok(song)=>{notes+=song.charts[0].notes;},
                Err(err)=>failed.push((path,err)),
            }
        }
    }
    assert!(failed.is_empty(),"{failed:?}");
    let songs=depot.songs();
    assert_eq!(count,43);assert_eq!(songs.len(),43);
    for s in &songs{
        let c=&s.charts[0];
        let mut p=Play::with_options(&fs::read(&c.path).unwrap(),c.offset,c.speed_170).unwrap();
        let mut t=0.;
        while t<p.end_time()+1.{p.update(t,true);t+=0.25;}
        assert_eq!(p.stats().total,p.stats().perfect,"{}",c.path);
    }
    println!("Phira offline install / reopen / autoplay  {count} ZIPs, {notes} notes");
}
#[test]
#[ignore="Only sends a public metadata query when PHIRA_CHECK_ONLINE is set"]
fn online_metadata(){
    if std::env::var_os("PHIRA_CHECK_ONLINE").is_none(){return;}
    let api=Client::new().unwrap();
    for (filter,query) in [(0,""),(1,""),(2,""),(3,""),(0,"Christmas")]{
        let page=api.page(&Query{text:query.into(),filter,page:1}).unwrap();
        assert!(!page.results.is_empty());
        let record=&page.results[0];
        assert!(!record.file.is_empty()&&record.id>0);
        println!("Phira /chart  filter={filter} query={query:?} total={}, rows={}",page.count,page.results.len());
        if filter==0 && query.is_empty(){
            let item=api.page(&Query{text:record.id.to_string(),..Default::default()}).unwrap();
            assert_eq!(item.results[0].id,record.id);
            println!("Phira /chart/:id  OK");
            for small in [true,false]{
                let image=api.art(record,small).expect("follow illustration GET through Phira CDN");
                assert!(image.width()>0&&image.height()>0);
                println!("Phira artwork GET  thumb={small} {}x{} pixels",image.width(),image.height());
            }
        }
    }
}

