//! Only list files in their own import folder. The installed copies live
//! under save/, so leaving the originals here never triggers an import.
use std::{fs, path::{Path,PathBuf}};

pub(crate) const SKINS:&str="Skins";
pub(crate) const CHARTS:&str="Charts";

#[cfg(any(test,target_os="android",target_os="ios"))]
pub(crate) fn prepare(root:&Path){
    for folder in [SKINS,CHARTS,"Fonts","Packs"] {
        if let Err(e)=fs::create_dir_all(root.join(folder)){
            eprintln!("无法创建导入目录 {folder}  {e}");
        }
    }
}

pub(crate) fn files(folder:&str,supported:impl Fn(&Path)->bool)->Vec<PathBuf>{
    let Ok(root)=std::env::current_dir() else{return Vec::new();};
    list(&root,folder,supported)
}

fn list(root:&Path,folder:&str,supported:impl Fn(&Path)->bool)->Vec<PathBuf>{
    let dir=root.join(folder);
    if !dir.exists(){let _=fs::create_dir_all(&dir);}
    let mut paths:Vec<_>=fs::read_dir(&dir).into_iter().flatten().flatten()
        .filter(|entry|entry.file_type().is_ok_and(|t|t.is_file()) &&
            !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry|entry.path())
        .filter(|p|supported(p))
        .collect();
    paths.sort();
    paths
}

#[cfg(test)]
mod tests{
    use super::*;

    #[test]
    fn separate_mobile_folders_keep_root_and_installed_files_out(){
        let root=std::env::temp_dir().join(format!("opphilon-inbox-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        prepare(&root);
        for name in ["SkinPack.zip","Base-4.1.0.zip","chart.pez","Skins/A.zip","Skins/B.phira","Skins/._A.zip",
            "Charts/B.zip","Charts/A.pez","Fonts/C.zip","Packs/Single-4.1.0.zip"]{
            fs::write(root.join(name),[]).unwrap();
        }
        prepare(&root);
        assert_eq!(list(&root,SKINS,|_|true),["Skins/A.zip","Skins/B.phira"].map(|p|root.join(p)));
        assert_eq!(list(&root,CHARTS,|_|true),["Charts/A.pez","Charts/B.zip"].map(|p|root.join(p)));
        fs::remove_dir_all(root).unwrap();
    }
}
