use super::*;
use axum::{body::Body,extract::{Path,Request},http::header};
use futures_util::StreamExt;
use sha2::{Digest,Sha256};
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;
use tempfile::NamedTempFile;
use std::time::Duration;
use StatusCode as S;

fn token(headers:&HeaderMap)->Result<&str,S>{
    headers.get(header::AUTHORIZATION).and_then(|v|v.to_str().ok())
        .and_then(|v|v.strip_prefix("Bearer ")).filter(|s|s.len()==32).ok_or(S::UNAUTHORIZED)
}
async fn store(hub:&Hub,code:&str,id:Id,ticket:u64,expected:&Pick,body:Body)->Result<Package,S>{
    let Source::Custom(hash)=&expected.source else{return Err(S::BAD_REQUEST)};
    let (file,path)=NamedTempFile::new_in(hub.scratch.path()).map_err(|_|S::INSUFFICIENT_STORAGE)?.into_parts();
    let mut output=tokio::fs::File::from_std(file);
    let mut digest=Sha256::new();
    let mut received=0u64;
    let mut last=0;
    let mut stream=body.into_data_stream();
    while let Some(chunk)=stream.next().await{
        let chunk=chunk.map_err(|_|S::BAD_REQUEST)?;
        received+=chunk.len() as u64;
        if received>expected.bytes||received>MAX_PACKAGE{return Err(S::PAYLOAD_TOO_LARGE);}
        digest.update(&chunk);
        output.write_all(&chunk).await.map_err(|_|S::INSUFFICIENT_STORAGE)?;
        let pct=(received*100/expected.bytes).min(99) as u8;
        if pct>=last+4{
            last=pct;
            let mut rooms=hub.lock();
            let live=rooms.get_mut(code).ok_or(S::GONE)?;
            let draft=live.game.room.upload.as_mut().filter(|u|u.id==ticket&&u.by==id).ok_or(S::CONFLICT)?;
            draft.percent=pct;
            live.notify();
        }
    }
    output.flush().await.map_err(|_|S::INSUFFICIENT_STORAGE)?;
    drop(output);
    if received!=expected.bytes||format!("{:x}",digest.finalize())!=*hash{return Err(S::UNPROCESSABLE_ENTITY);}
    let p=expected.clone();
    tokio::task::spawn_blocking(move||catalog::temporary(path,p)).await.map_err(|_|S::INTERNAL_SERVER_ERROR)?
        .map_err(|_|S::UNPROCESSABLE_ENTITY)
}

pub(super) async fn upload(State(hub):State<Hub>,Path((code,ticket)):Path<(String,u64)>,req:Request)->Result<S,S>{
    let _slot=hub.slots.try_acquire().map_err(|_|S::TOO_MANY_REQUESTS)?;
    let bearer=token(req.headers())?.to_string();
    let (id,expected)={
        let mut rooms=hub.lock();
        let live=rooms.get_mut(&code).ok_or(S::NOT_FOUND)?;
        let id=live.authorized(&bearer).ok_or(S::UNAUTHORIZED)?;
        if !live.game.room.upload.as_ref().is_some_and(|u|u.id==ticket&&u.by==id){
            return Err(S::CONFLICT);
        }
        if live.sending==Some(ticket){return Err(S::CONFLICT);}
        let pick=live.game.draft.clone().ok_or(S::CONFLICT)?;
        if let (Some(auth),Some(sub))=(&hub.accounts,&live.seats[&id].subject)&&!auth.charge_file(sub,true,pick.bytes,hub.now()){
            live.game.fail_upload(id,ticket);
            live.notify();
            return Err(S::TOO_MANY_REQUESTS);
        }
        live.sending=Some(ticket);
        (id,pick)
    };
    let result=tokio::time::timeout(Duration::from_secs(180),store(&hub,&code,id,ticket,&expected,req.into_body()))
        .await.unwrap_or(Err(S::REQUEST_TIMEOUT));
    let mut rooms=hub.lock();
    let live=rooms.get_mut(&code).ok_or(S::GONE)?;
    if live.authorized(&bearer)!=Some(id)||live.sending!=Some(ticket){return Err(S::CONFLICT);}
    live.sending=None;
    match result{
        Ok(file)=>{
            live.game.commit(id,ticket).map_err(|_|S::CONFLICT)?;
            live.relay=Some(Arc::new(file));
            live.notify();
            Ok(S::CREATED)
        }
        Err(e)=>{live.game.fail_upload(id,ticket);live.notify();Err(e)}
    }
}

pub(super) async fn download(State(hub):State<Hub>,Path((code,revision,key,part)):Path<(String,u64,String,String)>,
    headers:HeaderMap)->Result<Response,S>{
    let token=token(&headers)?;
    let file={
        let rooms=hub.lock();
        let live=rooms.get(&code).ok_or(S::NOT_FOUND)?;
        let id=live.authorized(token).ok_or(S::UNAUTHORIZED)?;
        let file=if revision==0{
            hub.catalog.iter().find(|p|matches!(&p.pick.source,Source::Server(h) if h==&key)).cloned()
        }else{
            live.relay.as_ref().filter(|p|live.game.room.revision==revision&&matches!(&p.pick.source,
                Source::Custom(h)|Source::Pack{hash:h,..} if h==&key)).cloned()
        }.ok_or(S::NOT_FOUND)?;
        let bytes=if part=="package"{file.pick.bytes}else{file.preview.as_ref().map_or(0,|p|p.len()as u64)};
        if let (Some(auth),Some(sub))=(&hub.accounts,&live.seats[&id].subject)&&!auth.charge_file(sub,false,bytes,hub.now()){
            return Err(S::TOO_MANY_REQUESTS);
        }
        file
    };
    let (body,size)=match part.as_str(){
        "package"=>{
            let input=tokio::fs::File::open(&file.path).await.map_err(|_|S::NOT_FOUND)?;
            (Body::from_stream(ReaderStream::new(input)),file.pick.bytes)
        }
        "preview"=>{
            let buf=file.preview.as_ref().ok_or(S::NOT_FOUND)?;
            (Body::from(buf.clone()),buf.len() as u64)
        }
        _=>return Err(S::NOT_FOUND),
    };
    Ok(Response::builder().header(header::CACHE_CONTROL,"no-store")
        .header(header::CONTENT_TYPE,"application/octet-stream").header(header::CONTENT_LENGTH,size)
        .body(body).unwrap())
}
