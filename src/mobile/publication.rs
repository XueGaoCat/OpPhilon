//! Android storage visibility after a successful directory rename.
use std::{
    fs,io,
    path::{Path,PathBuf},
    time::Duration,
};

/// Collect the expected paths while the staging tree is still visible.
/// Walking only the destination can miss a temporarily invisible subdirectory.
pub(super) fn relative_files(root:&Path)->io::Result<Vec<PathBuf>>{
    let mut files=Vec::new();
    let mut pending=vec![PathBuf::new()];
    while let Some(dir)=pending.pop(){
        for entry in fs::read_dir(root.join(&dir))?{
            let item=entry?;
            let path=dir.join(item.file_name());
            let kind=item.file_type()?;
            if kind.is_dir(){pending.push(path);}
            else if kind.is_file(){files.push(path);}
        }
    }
    Ok(files)
}

fn check(mut pending:Vec<PathBuf>,mut open:impl FnMut(&Path)->io::Result<()>,
         mut wait:impl FnMut(Duration))->io::Result<()>{
    // Retry failed paths as a batch. Never delay an ordinary successful
    // install, and bound the total backoff independently of the song count.
    for delay_ms in [0,0,8,16,32,64,128,256,512,1024]{
        if delay_ms!=0{wait(Duration::from_millis(delay_ms));}
        let mut missing=Vec::new();
        for file in pending{
            match open(&file) {
                Ok(())=>{},
                Err(e) if e.kind()==io::ErrorKind::NotFound=>missing.push(file),
                Err(e)=>return Err(e),
            }
        }
        if missing.is_empty(){return Ok(());}
        pending=missing;
    }
    Err(io::Error::new(io::ErrorKind::NotFound,format!("安装后无法访问 {}",pending[0].display())))
}

pub(super) fn verify(dir:&Path,files:Vec<PathBuf>)->io::Result<()>{
    check(files,|rel|fs::File::open(dir.join(rel)).map(drop),std::thread::sleep)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn transient_missing_files_are_retried_without_rechecking_ready_files(){
        let mut attempts=[0,0,0];
        let mut waits=Vec::new();
        check(["0","1","2"].map(PathBuf::from).to_vec(),|file|{
            let i=file.to_str().unwrap().parse::<usize>().unwrap();
            attempts[i]+=1;
            if attempts[i]<=[0,1,4][i]{Err(io::ErrorKind::NotFound.into())}else{Ok(())}
        },|d|waits.push(d.as_millis())).unwrap();
        assert_eq!(attempts,[1,2,5]);
        assert_eq!(waits,[8,16,32]);
        assert!(check(vec!["never".into()],|_|Err(io::ErrorKind::NotFound.into()),|_|{}).is_err());
        assert!(check(vec!["denied".into()],|_|Err(io::ErrorKind::PermissionDenied.into()),
            |_|panic!("permanent error must not retry")).is_err());
    }

    #[test]
    fn nested_and_hidden_files_survive_publication(){
        let dir=std::env::temp_dir().join(format!("opphilon-publish-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&dir).unwrap();
        let staging=dir.join("staging");
        let dest=dir.join("active");
        fs::create_dir_all(staging.join("songs/000")).unwrap();
        fs::write(staging.join("songs/000/test.json"),"{}").unwrap();
        fs::write(staging.join(".receipt"),"ok").unwrap();
        let files=relative_files(&staging).unwrap();
        assert_eq!(files.len(),2);
        fs::rename(&staging,&dest).unwrap();
        verify(&dest,files).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
}
