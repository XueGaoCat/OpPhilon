//! Build small GPU-friendly caches for imported covers and temporary chapter art.
//! Original illustrations live next to the charts. Keep any user-drawn panels.
use image::imageops::FilterType;
use std::{fs, path::{Path,PathBuf}};

fn stale(src:&Path,dst:&Path)->bool{
    let modified=|p:&Path|fs::metadata(p).and_then(|m|m.modified()).ok();
    modified(src)>modified(dst)
}
fn prepare(src:&Path,blur:&Path,thumb:Option<&Path>)->Result<(),Box<dyn std::error::Error>>{
    if !stale(src,blur)&&thumb.is_none_or(|path|!stale(src,path)){return Ok(())}
    let art=image::open(src)?;
    let small=art.resize(512,270,FilterType::Triangle);
    if let Some(dst)=thumb {small.save(dst)?;}
    small.resize(256,135,FilterType::Triangle).blur(5.2).save(blur)?;
    Ok(())
}

fn main()->Result<(),Box<dyn std::error::Error>>{
    let packs:serde_json::Value=serde_json::from_slice(&fs::read("assets/extra/catalog.json")?)?;
    let mut count=0;
    for song in packs["songs"].as_array().ok_or("songs")?{
        let src=Path::new(song["cover"].as_str().ok_or("cover")?);
        prepare(src,Path::new(song["blur"].as_str().ok_or("blur")?),Some(Path::new(song["thumb"].as_str().ok_or("thumb")?)))?;
        let key=song["chapter"].as_str().ok_or("chapter")?;
        if matches!(key,"ExtraSP"|"ExtraDL"){
            let dest=PathBuf::from(format!("assets/ui/{key}.png"));
            if !dest.exists(){fs::copy(src,&dest)?;}
            prepare(&dest,&PathBuf::from(format!("assets/ui/{key}Blur.png")),None)?;
        }
        count+=1;
    }
    for item in packs["legacy"].as_array().ok_or("legacy")?{
        let chart=&item["chart"];
        prepare(Path::new(chart["cover"].as_str().ok_or("LY cover")?),
            Path::new(chart["blur"].as_str().ok_or("LY blur")?),None)?;
        count+=1;
    }
    println!("Prepared {count} cover sets for SP, DL and LY");
    Ok(())
}
