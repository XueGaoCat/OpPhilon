//! Run after building local private packs. No install or player data is used.
use opphilon::{assets_pack::import_pack, data::{Data, Profile}, play::Play};
use std::{env, fs, path::{Path, PathBuf}};

#[test]
#[ignore = "Requires the split ZIPs in dist/AssetsPacks and space for an isolated install"]
fn install_chapters_out_of_order_and_load_every_chart(){
    let project = env::current_dir().unwrap();
    let directory = project.join("dist/AssetsPacks");
    let mut packs: Vec<_> = fs::read_dir(&directory).unwrap().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext|ext=="zip")).collect();
    let base = packs.remove(packs.iter().position(|p|{
        let mut archive=zip::ZipArchive::new(fs::File::open(p).unwrap()).unwrap();
        let info:serde_json::Value=serde_json::from_reader(archive.by_name("assetspack.json").unwrap()).unwrap();
        info["kind"]=="base"
    }).expect("missing split base ZIP"));
    packs.sort_by_key(|p|std::cmp::Reverse(p.file_name().unwrap().to_owned()));
    let keep = env::var_os("OPPHILON_PACK_TEST_DIR");
    let root = keep.as_ref().map(PathBuf::from).unwrap_or_else(||env::temp_dir()
        .join(format!("opphilon-test-chapters-{}",std::process::id())));
    fs::create_dir(&root).unwrap();
    let root = fs::canonicalize(root).unwrap();
    let install = |file:&Path|import_pack(file,&root,&mut |_|{}).unwrap();
    install(&base);
    env::set_current_dir(&root).unwrap();
    let tutorial = Data::load().unwrap();
    assert_eq!(tutorial.songs.len(),1);
    assert_eq!(tutorial.songs[0].id,"Introduction");
    assert_eq!(Profile::load(&tutorial).last_song,0);
    assert_eq!(tutorial.chapters.iter().filter(|c|c.missing()).count(),packs.len()+1);
    for (n,file) in packs.iter().enumerate(){
        let manifest=install(file);
        let db=Data::load().unwrap();
        assert_eq!(db.chapters.iter().filter(|c|!c.community()&&!c.missing()).count(),n+2);
        assert!(db.songs.iter().any(|s| s.chapter==manifest.chapter));
        eprintln!("{} / {}    {}    {} songs",n+1,packs.len(),manifest.chapter,db.songs.len());
    }
    let db=Data::load().unwrap();
    let order:serde_json::Value=serde_json::from_slice(&fs::read("assets/chapters.json").unwrap()).unwrap();
    assert_eq!(order["order"],serde_json::json!(db.songs.iter().map(|s| &s.id).collect::<Vec<_>>()));
    assert_eq!(db.chapters[0].members.len(),db.songs.len()-1);
    let mut charts=0;
    let mut errors=vec![];
    for song in &db.songs{
        for chart in song.charts.iter().chain(song.variants.iter().flat_map(|v|&v.charts)){
            match Play::load_file(&chart.path,chart.offset,chart.speed_170) {
                Ok(play)=>assert!(play.stats().total>0,"{}",chart.path),
                Err(e)=>errors.push(format!("{}  {e}",chart.path)),
            }
            charts+=1;
        }
    }
    for name in ["Spas_Unlock","Iga_Main","Rrharil_Unlock","DF_Unlock","ToPhase2"]{
        let path=opphilon::data::media_path(&format!("assets/video/{name}.mp4"));
        assert!(Path::new(&path).is_file(),"{path}");
    }
    assert!(Path::new(&opphilon::audio::local("Clock")).is_file());
    env::set_current_dir(project).unwrap();
    if keep.is_none(){fs::remove_dir_all(root).unwrap();}
    eprintln!("{} tracks and {} charts including variants",db.songs.len(),charts);
    assert!(errors.is_empty(),"{errors:?}");
}
