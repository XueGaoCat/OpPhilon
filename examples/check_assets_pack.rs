use std::path::PathBuf;
fn main(){
    let pack=PathBuf::from(std::env::args_os().nth(1).unwrap()).canonicalize().unwrap();
    let root=PathBuf::from(std::env::args_os().nth(2).unwrap());
    if !root.join("assets-pack.json").exists(){
        let installed=opphilon::assets_pack::import_pack(&pack,&root,&mut |_|{}).unwrap();
        println!("Installed {} files, {} bytes",installed.files,installed.bytes);
    }
    std::env::set_current_dir(root).unwrap();
    let data=opphilon::data::Data::load().unwrap();
    let mut count=0;let mut errors=Vec::new();let mut tracks=std::collections::BTreeSet::new();
    for song in &data.songs {
        tracks.insert(song.audio.as_str());
        for chart in &song.charts { if let Some(v)=chart.audio.as_deref(){tracks.insert(v);} }
        for variant in &song.variants {tracks.insert(variant.audio.as_str());}
        for c in song.charts.iter().chain(song.variants.iter().flat_map(|v|&v.charts)) {
            count+=1;
            if let Err(e)=opphilon::play::Play::load_file(&c.path,c.offset,c.speed_170){errors.push(format!("{} {}: {}",song.id,c.path,e));}
        }
    }
    for path in &tracks {
        match std::fs::File::open(path).map_err(|e|e.to_string()).and_then(|f|rodio::Decoder::try_from(f).map_err(|e|e.to_string())) {
            Ok(mut d)=>{if d.next().is_none(){errors.push(format!("{path}: empty audio"));}},
            Err(e)=>errors.push(format!("{path}: {e}")),
        }
    }
    println!("{} songs, {count} charts, {} playable audio sources",data.songs.len(),tracks.len());
    assert!(errors.is_empty(),"{} errors:\n{}",errors.len(),errors.join("\n"));
}
