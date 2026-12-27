//! Platform document panels return local paths only after copying the selection.
//! Keep cloud providers and stream I/O off both the game loop and the UI thread.
use std::path::PathBuf;

type Selection = Result<Vec<PathBuf>,String>;

#[cfg(target_os="ios")]
mod ios;
#[cfg(target_os="ios")]
pub(crate) use ios::{begin,poll};

#[cfg(target_os="android")]
pub(crate) fn begin(folder:&std::path::Path,extensions:&[&str],multi:bool)->Result<(),String>{
    use super::imp::{activity,with_env};
    use jni::{jni_sig,jni_str,objects::JValue};
    let started=with_env(|env| {
        let owner=activity(env)?;
        let directory=env.new_string(folder.to_string_lossy())?;
        let extensions=env.new_string(extensions.join(","))?;
        env.call_method(&owner,jni_str!("mobilePickFiles"),
            jni_sig!("(Ljava/lang/String;Ljava/lang/String;Z)Z"),
            &[JValue::Object(&directory),JValue::Object(&extensions),JValue::Bool(multi)])?.z()
    });
    if started==Some(true){ Ok(()) }else{ Err("无法启动系统文件选择器".into()) }
}

#[cfg(any(test,target_os="android"))]
fn decode(text:&str)->Selection{
    if let Ok(error)=serde_json::from_str::<String>(text){return Err(error);}
    serde_json::from_str(text).map_err(|_|"无法解析系统返回的文件列表".into())
}

#[cfg(target_os="android")]
pub(crate) fn poll()->Option<Selection>{
    use super::imp::{activity,with_env};
    use jni::{jni_sig,jni_str,objects::JString};
    with_env(|env|{
        let owner=activity(env)?;
        let reply=env.call_method(&owner,jni_str!("mobileTakeFiles"),
            jni_sig!("()Ljava/lang/String;"),&[])?.l()?;
        if reply.is_null(){return Ok(None);}
        // SAFETY: mobileTakeFiles returns a local java.lang.String or null.
        let text=unsafe { JString::from_raw(env,reply.as_raw()) };
        Ok(Some(decode(&text.to_string())))
    }).unwrap_or_else(||Some(Err("未能读取系统所选文件".into())))
}

#[cfg(any(test,target_os="ios"))]
mod copy;

#[cfg(test)]
#[test]
fn android_document_reply_handles_cancel_error_and_unicode(){
    assert!(decode("[]").unwrap().is_empty());
    assert_eq!(decode(r#""文件过大""#).unwrap_err(),"文件过大");
    assert_eq!(decode(r#"["/Charts/难度 1.pez","/Charts/二.zip"]"#).unwrap(),
        [PathBuf::from("/Charts/难度 1.pez"),PathBuf::from("/Charts/二.zip")]);
    assert!(decode("null").is_err());
}
