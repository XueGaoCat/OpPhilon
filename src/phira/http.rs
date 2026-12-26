//! Public Phira HTTP client (desktop) with a no-network stub on mobile. The
//! mobile build keeps the same API surface so the workshop UI still compiles,
//! and reports "online charts are not supported yet" at runtime.
use super::{Depot,Entry,Page,Query};
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
use super::PAGE_SIZE;
use crate::data::Song;
use std::io::{self,Read,Write};

const MIB:u64=1024*1024;
pub(super) const MAX_PACKAGE:u64=192*MIB;

#[derive(Debug,Clone,Copy,PartialEq)]
pub enum Progress {
    Connecting,
    Receiving(u64,Option<u64>),
    Checking,
    Preparing,
}

pub(super) fn transfer(mut input:impl Read,mut output:impl Write,total:Option<u64>,progress:&mut impl FnMut(Progress)->bool)->Result<(),String>{
    if total.is_some_and(|n|n>MAX_PACKAGE){return Err("谱面包超过 192 MB".into());}
    let mut buf=vec![0u8;64*1024];
    let mut received=0;
    let mut next=0;
    loop {
        let n=match input.read(&mut buf){
            Ok(0)=>break, Ok(n)=>n,
            Err(e) if e.kind()==io::ErrorKind::Interrupted=>continue,
            Err(_)=>return Err("下载中断，请重试".into()),
        };
        received+=n as u64;
        if received>MAX_PACKAGE{return Err("谱面包超过 192 MB".into());}
        output.write_all(&buf[..n]).map_err(|_|"保存下载失败，请检查磁盘空间")?;
        if received>=next{
            if !progress(Progress::Receiving(received,total)){return Err("已取消下载".into());}
            next=received+64*1024;
        }
    }
    if received==0||total.is_some_and(|n|n!=received){return Err("谱面包不完整，请重新下载".into());}
    Ok(())
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
mod backend {
    use super::*;
    use reqwest::{Url,blocking::{Client as Http,Response},redirect::Policy};
    use std::time::Duration;

    const HOSTS:[&str;2]=["https://phira.5wyxi.com","https://api.phira.cn"];

    #[derive(Clone)]
    pub struct Client { http:Http }

    fn trusted(url:&Url)->bool{
        url.scheme()=="https" && url.username().is_empty() && url.password().is_none() &&
            url.port_or_known_default()==Some(443) && matches!(url.host_str(),Some(
                "phira.5wyxi.com"|"phira-cdn.5wyxi.com"|"api.phira.cn"|"files.phira.cn"|"phira.mivik.cn"|"phira.moe"|"files.phira.moe"
            ))
    }
    fn network_error(e:reqwest::Error)->String{
        if e.is_timeout(){"连接 Phira 超时，请重试".into()}
        else if e.is_connect(){"无法连接 Phira，请检查网络".into()}
        else if e.is_redirect(){"下载地址暂不可用".into()}
        else {"Phira 连接中断，请重试".into()}
    }
    fn status(r:Response)->Result<Response,String>{
        match r.status().as_u16(){
            200=>Ok(r),
            300..=399=>Err("无法跟随 Phira 文件服务的跳转，请刷新重试".into()),
            401|403=>Err("谱面未公开或暂无下载权限".into()),
            404=>Err("未找到此谱面，可能已被移除".into()),
            429=>Err("访问过于频繁，请稍后再试".into()),
            n=>Err(format!("Phira 暂时不可用  HTTP {n}")),
        }
    }
    fn limited(r:Response,limit:u64)->Result<Vec<u8>,String>{
        if r.content_length().is_some_and(|n|n>limit){return Err("远程文件过大".into());}
        let mut out=Vec::new();
        r.take(limit+1).read_to_end(&mut out).map_err(|_|"接收数据失败")?;
        if out.len() as u64>limit||out.is_empty(){return Err("远程文件大小异常".into());}
        Ok(out)
    }

    impl Client {
        pub fn new()->Result<Self,String>{
            Http::builder().user_agent(concat!("OpPhilon/",env!("CARGO_PKG_VERSION")))
                .connect_timeout(Duration::from_secs(8))
                .timeout(Duration::from_secs(20))
                .redirect(Policy::custom(|attempt|{
                    if attempt.previous().len()<4 && trusted(attempt.url()){attempt.follow()}else{attempt.stop()}
                }))
                .build().map(|http|Self{http}).map_err(network_error)
        }
        fn endpoint(host:&str,q:&Query)->Result<Url,String>{
            let mut url=Url::parse(host).map_err(|_|"服务地址有误")?;
            if let Some(id)=q.id()?{
                url.set_path(&format!("/chart/{id}"));
            }else{
                url.set_path("/chart");
                let mut pairs=url.query_pairs_mut();
                pairs.append_pair("page",&q.page.max(1).to_string())
                     .append_pair("pageNum",&PAGE_SIZE.to_string()).append_pair("order","-updated");
                if (1..=3).contains(&q.filter){pairs.append_pair("type",&(q.filter-1).to_string());}
                if !q.text.trim().is_empty(){pairs.append_pair("search",q.text.trim());}
            }
            Ok(url)
        }
        pub fn page(&self,q:&Query)->Result<Page,String>{
            let requested=q.id()?;
            let mut last=String::new();
            for host in HOSTS{
                let url=Self::endpoint(host,q)?;
                let res=match self.http.get(url).send(){
                    Ok(resp) if !resp.status().is_server_error()=>status(resp)?,
                    Ok(resp)=>{last=format!("Phira 暂时不可用  HTTP {}",resp.status().as_u16());continue;}
                    Err(e)=>{last=network_error(e);continue;}
                };
                let bytes=limited(res,3*MIB)?;
                let mut page=if let Some(id)=requested{
                    let entry:Entry=serde_json::from_slice(&bytes).map_err(|_|"无法读取谱面详情")?;
                    if entry.id!=id{return Err("未找到匹配的谱面 ID".into());}
                    Page{count:1,results:vec![entry]}
                }else{
                    serde_json::from_slice(&bytes).map_err(|_|"无法读取在线列表，请刷新重试")?
                };
                page.results.retain(|r|r.id>0);
                page.results.truncate(PAGE_SIZE);
                for entry in &mut page.results{entry.clean();}
                return Ok(page);
            }
            Err(last)
        }
        fn file(&self,link:&str,timeout:u64)->Result<Response,String>{
            let url=Url::parse(link).map_err(|_|"这张谱面没有可用的下载地址")?;
            if !trusted(&url){return Err("此文件不是来自 Phira 的 HTTPS 地址".into());}
            status(self.http.get(url).timeout(Duration::from_secs(timeout)).send().map_err(network_error)?)
        }
        pub fn art(&self,entry:&Entry,small:bool)->Result<image::RgbaImage,String>{
            let original=&entry.illustration;
            let thumbnail=if !small||original.contains('?'){None}
                else if original.starts_with("https://phira.5wyxi.com/files/")||original.starts_with("https://files.phira.cn/"){
                    Some(format!("{original}.thumbnail"))
                }else if original.starts_with("https://phira.mivik.cn/"){
                    Some(format!("{original}?imageView/0/w/400/h/225"))
                }else{None};
            let decode=|url:&str,secs,limit|{
                let bytes=limited(self.file(url,secs)?,limit)?;
                super::super::package::picture(&bytes)
            };
            let picture=match thumbnail.and_then(|url|decode(&url,9,3*MIB).ok()){
                Some(img)=>img,
                None=>decode(original,18,20*MIB)?,
            };
            let (w,h)=if small{(480,270)}else{(1280,800)};
            Ok(if picture.width()<=w&&picture.height()<=h{picture.into_rgba8()}
                else{picture.resize(w,h,image::imageops::FilterType::Triangle).into_rgba8()})
        }
        pub fn install(&self,entry:&Entry,depot:&Depot,mut progress:impl FnMut(Progress)->bool)->Result<Song,String>{
            if !progress(Progress::Connecting){return Err("已取消下载".into());}
            let body=self.file(&entry.file,180)?;
            let length=body.content_length().filter(|&n|n>0);
            depot.receive(entry,body,length,progress)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn addresses_and_search_encoding(){
            let q=Query{text:"水 & 月 #1".into(),filter:2,page:3};
            let url=Client::endpoint(HOSTS[0],&q).unwrap();
            let pairs:std::collections::HashMap<_,_>=url.query_pairs().collect();
            assert_eq!(pairs["page"],"3");
            assert_eq!(pairs["search"],"水 & 月 #1");
            assert_eq!(pairs["type"],"1");
            assert!(trusted(&url));
            assert!(trusted(&Url::parse("https://phira-cdn.5wyxi.com/files/cover.thumbnail").unwrap()));
            for s in ["http://phira.5wyxi.com/files/f","https://files.phira.cn.example.org/a","https://localhost/a"]{
                assert!(!trusted(&Url::parse(s).unwrap()));
            }
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
mod backend {
    use super::*;
    const MESSAGE:&str="移动端暂不支持在线谱面，请导入本地 Phira 谱面包";
    #[derive(Clone)]
    pub struct Client;
    impl Client {
        pub fn new()->Result<Self,String>{Err(MESSAGE.into())}
        pub fn page(&self,_q:&Query)->Result<Page,String>{Err(MESSAGE.into())}
        pub fn art(&self,_entry:&Entry,_small:bool)->Result<image::RgbaImage,String>{Err(MESSAGE.into())}
        pub fn install(&self,_entry:&Entry,_depot:&Depot,_progress:impl FnMut(Progress)->bool)->Result<Song,String>{Err(MESSAGE.into())}
    }
}

pub use backend::Client;
