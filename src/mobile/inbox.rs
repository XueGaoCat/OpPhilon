//! Prepare independent inboxes before the first launch. File selection lives
//! in app::file_picker, while installed content stays in save/.
#[cfg(any(test,target_os="android",target_os="ios"))]
use std::{fs, path::Path};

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

