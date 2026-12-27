//! Discover public assets by their manifests. A download may keep its short
//! name, and copying the whole dist/AssetsPacks directory also works.
use super::{chapters,pack_directory,read_manifest,PackManifest,INSTALLED_MANIFEST_FILE,PACK_MANIFEST_FILE};
use std::{fs,io::BufReader,path::{Path,PathBuf}};
use zip::ZipArchive;

/// Read just the manifest for discovery. Full path, size, index and media
/// validation still runs in the import worker before the live install changes.
fn manifest(path:&Path)->Option<PackManifest>{
    let file=fs::File::open(path).ok()?;
    let mut zip=ZipArchive::new(BufReader::new(file)).ok()?;
    let index=zip.index_for_name(PACK_MANIFEST_FILE).or_else(||{
        let name=zip.file_names().filter(|name|{
            let mut parts=name.rsplit(['/', '\\']);
            parts.next().is_some_and(|n|n.eq_ignore_ascii_case(PACK_MANIFEST_FILE))
                && parts.count()<=1
        }).min_by_key(|s|s.len())?;
        zip.index_for_name(name)
    })?;
    read_manifest(&mut zip,index).ok()
}

fn receipt(path:&Path)->Option<PackManifest>{
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn installed(root:&Path,m:&PackManifest)->Option<PackManifest>{
    let file=if m.kind=="chapter"{
        let dir=root.join("chapters").join(&m.chapter);
        if !dir.join("catalog.json").is_file(){return None;}
        dir.join(chapters::RECEIPT)
    }else{
        if !root.join("assets/catalog.json").is_file() ||
            (m.kind=="base" && !root.join("assets/chapters.json").is_file()){return None;}
        root.join(INSTALLED_MANIFEST_FILE)
    };
    receipt(&file)
}

fn same_build(old:&PackManifest,m:&PackManifest)->bool{
    old.format==m.format && old.kind==m.kind && old.chapter==m.chapter &&
    old.game==m.game && old.version==m.version && old.created_at==m.created_at &&
    (m.bytes==0 || m.bytes==old.bytes) && (m.files==0 || m.files==old.files)
}

pub(super) fn discover(root:&Path,startup:bool)->Vec<PathBuf>{
    let mut dirs=vec![root.to_path_buf(),root.join("Packs"),root.join("AssetsPacks")];
    #[cfg(target_os="ios")]
    if let Some(parent)=root.parent().filter(|p|p.ends_with("Documents")){
        dirs.extend([parent.to_owned(),parent.join("Packs"),parent.join("AssetsPacks")]);
    }
    let have_base=root.join("assets/catalog.json").is_file();
    let mut split=Vec::new();
    let mut legacy=Vec::new();
    let mut exact=None;
    let mut invalid=Vec::new();
    for dir in dirs.drain(..){
        for file in pack_directory(&dir) {
            let stem=file.file_stem().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
            let info=manifest(&file);
            if let Some(m)=info.as_ref().filter(|m|m.format==2){
                // The same file may have been copied to Packs as a workaround.
                if !split.iter().any(|(_,other)|m==other){split.push((file,m.clone()));}
            }else if stem=="assetspack"{
                exact.get_or_insert(file);
            }else if info.is_some() || stem.starts_with("opphilon-assetspack-"){
                legacy.push(file);
            }else if stem.starts_with("base-") || dir.ends_with("AssetsPacks") || dir.ends_with("Packs"){
                // Preserve the actual filename for a damaged archive error.
                invalid.push(file);
            }
        }
    }
    let mut files=Vec::new();
    if !split.is_empty(){
        // An old single ZIP often remains beside the new split release. It
        // must never mask the split base or be imported as a second base.
        split.sort_by_key(|(_,m)|m.kind=="chapter");
        let mut all=Vec::new();
        for (file,m) in split{
            let old=installed(root,&m);
            if startup && have_base{
                // Launching the game may add compatible missing chapters.
                // Never silently replace the user's existing installation.
                if m.kind!="chapter" || chapters::check_target(root,&m).is_err(){continue;}
            }
            if !old.as_ref().is_some_and(|prior|same_build(prior,&m)){
                files.push(file.clone());
            }
            all.push(file);
        }
        if files.is_empty() && !startup && invalid.is_empty(){
            // An explicit read with no changes is also a repair operation.
            return all;
        }
    }else if !startup || !have_base{
        if let Some(file)=exact{files.push(file);}
        else if legacy.len()==1{files.extend(legacy);}
    }
    if !startup || !have_base {files.extend(invalid);}
    files
}
