//! Persist a batch of temporary iOS document URLs. Never overwrite an inbox
//! file or silently rename an audio file referenced by a loose chart.
use super::Selection;
use std::{fs::{self,File},io,path::{Path,PathBuf},collections::HashSet};

pub(super) fn save(folder:&Path, extensions:&[&str], files:&[PathBuf])->Selection{
    if files.is_empty(){return Ok(vec![]);}
    let mut names=HashSet::new();
    let mut related=false;
    for source in files{
        let name=source.file_name().and_then(|v|v.to_str()).ok_or("无法识别文件名")?;
        let ext=source.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        if name.starts_with('.')||name.contains('\\')||!extensions.contains(&ext.as_str()){
            return Err(format!("不支持此文件格式  {name}"));
        }
        if !names.insert(name.to_lowercase()){return Err("请分批选择同名文件".into());}
        related|=ext!="zip"&&ext!="pez";
    }
    fs::create_dir_all(folder).map_err(|e|format!("无法创建导入目录  {e}"))?;
    let mut folder=folder.to_owned();
    let group=files.len()>1&&folder.ends_with("Charts")&&related;
    if group {
        let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default().as_millis();
        folder.push(format!("Import-{stamp}"));
        fs::create_dir(&folder).map_err(|e|format!("无法创建导入子目录  {e}"))?;
    }
    let mut created=vec![];
    for source in files{
        let name=source.file_name().unwrap();
        let stem=source.file_stem().unwrap().to_string_lossy();
        let ext=source.extension().unwrap().to_string_lossy();
        let mut path=folder.join(name);
        let copy=||->io::Result<()>{
            let mut input=File::open(source)?;
            let mut n=1;
            let mut output=loop{
                match File::create_new(&path){
                    Ok(file)=>break file,
                    Err(e) if !group&&e.kind()==io::ErrorKind::AlreadyExists=>{
                        n+=1;
                        path=folder.join(format!("{stem} ({n}).{ext}"));
                    }
                    Err(e)=>return Err(e)
                }
            };
            created.push(path);
            io::copy(&mut input,&mut output)?;
            Ok(())
        };
        if let Err(error)=copy(){
            for path in created{let _=fs::remove_file(path);}
            if group{let _=fs::remove_dir(folder);}
            return Err(format!("无法复制 {}  {error}",name.to_string_lossy()));
        }
    }
    Ok(created)
}

#[cfg(test)]
#[test]
fn copies_are_isolated_and_failed_batches_roll_back(){
    let root=std::env::temp_dir().join(format!("opphilon-docs-{}-{}",std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&root).unwrap();
    let charts=root.join("Charts");
    let chart=root.join("测试.json");
    let audio=root.join("music.ogg");
    fs::write(&chart,"chart").unwrap();
    fs::write(&audio,"sound").unwrap();
    let exts=&["json","ogg"];
    let first=save(&charts,exts,std::slice::from_ref(&chart)).unwrap();
    fs::write(&chart,"changed").unwrap();
    let second=save(&charts,exts,std::slice::from_ref(&chart)).unwrap();
    assert_eq!(fs::read(&first[0]).unwrap(),b"chart");
    assert_eq!(fs::read(&second[0]).unwrap(),b"changed");
    assert!(save(&charts,exts,&[chart.clone(),root.join("absent.ogg")]).is_err());
    assert_eq!(fs::read_dir(&charts).unwrap().count(),2);
    assert!(save(&charts,exts,&[root.join("bad.zip")]).is_err());
    let pair=save(&charts,exts,&[chart,audio]).unwrap();
    assert_eq!(pair[0].parent(),pair[1].parent());
    assert!(pair[0].ends_with("测试.json")&&pair[1].ends_with("music.ogg"));
    assert!(pair[0].parent()!=Some(&charts));
    fs::remove_dir_all(root).unwrap();
}
