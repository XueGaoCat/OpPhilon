//! HTTP chart distribution and WebSocket room sessions.
mod state;
mod connection;
mod files;
mod catalog;
mod packs;
mod accounts;
mod history;
mod moderation;
#[cfg(feature="qq")]
mod qq;
#[cfg(feature="qq")]
pub use qq::QqConfig;
use crate::*;
use std::{collections::HashMap,io,net::SocketAddr,path::{Path,PathBuf},sync::{Arc,Mutex},time::{Duration,Instant}};
use axum::{Router,extract::State,response::{Html,IntoResponse,Response},http::{HeaderMap,StatusCode},routing::{get,put}};
use tokio::sync::{broadcast,Semaphore,oneshot};
use catalog::Package;
use connection::Seat;
use state::Game;

struct Live{
    game:Game,
    seats:HashMap<Id,Seat>,
    updates:broadcast::Sender<Reply>,
    history:history::History,
    relay:Option<Arc<Package>>,
    sending:Option<u64>,
}
impl Live{
    fn new(code:String,mode:Mode)->Self{
        Self{game:Game::new(code,mode),seats:HashMap::new(),updates:broadcast::channel(64).0,
            history:history::History::default(),relay:None,sending:None}
    }
    fn notify(&mut self){
        if self.game.room.pick.is_none(){self.relay=None;}
        let delta=self.history.observe(&self.game.room);
        let _=self.updates.send(Reply::State(self.game.room.clone()));
        if !delta.is_empty(){let _=self.updates.send(Reply::Log(delta));}
    }
    fn attach(&mut self,id:Id,connection:u128,subject:Option<String>)->String{
        let token=format!("{:032x}",rand::random::<u128>());
        self.seats.insert(id,Seat{token:token.clone(),connection,expire_at:None,subject});
        token
    }
    fn authorized(&self,token:&str)->Option<Id>{
        self.seats.iter().find(|(_,s)|s.token==token).map(|(id,_)|*id)
    }
    fn remove(&mut self,id:Id,now:u64){self.seats.remove(&id);self.game.leave(id,now);}
}
type Rooms=HashMap<String,Live>;
#[derive(Clone)]
struct Hub{
    rooms:Arc<Mutex<Rooms>>,
    born:Instant,
    catalog:Arc<Vec<Arc<Package>>>,
    slots:Arc<Semaphore>,
    accounts:Option<Arc<accounts::Accounts>>,
    qq_contact:Option<QqContact>,
    filter:Option<Arc<moderation::Filter>>,
    packs:Arc<Vec<packs::Entry>>,
    /// Per-process scratch space for built-in charts, uploads and
    /// materialized AssetsPack charts. It must not depend on the OS temp dir.
    scratch:Arc<tempfile::TempDir>,
}
impl Hub{
    fn lock(&self)->std::sync::MutexGuard<'_,Rooms>{self.rooms.lock().unwrap_or_else(|e|e.into_inner())}
    fn now(&self)->u64{self.born.elapsed().as_millis() as u64}
    fn cleanup(&self){
        let now=self.now();
        if let Some(accounts)=&self.accounts{accounts.cleanup(now);}
        self.lock().retain(|_,live|{
            let expired:Vec<_>=live.seats.iter().filter(|(_,s)|s.expire_at.is_some_and(|t|t<=now)).map(|(&p,_)|p).collect();
            for &id in &expired{live.remove(id,now);}
            if live.game.tick(now)||!expired.is_empty(){live.notify();}
            !live.seats.is_empty()
        });
    }
}
fn scratch(library:&Path)->io::Result<tempfile::TempDir>{
    let mut bases=vec![library.to_path_buf()];
    if let Ok(exe)=std::env::current_exe()
        &&let Some(parent)=exe.parent(){bases.push(parent.to_path_buf());}
    if let Ok(cwd)=std::env::current_dir(){bases.push(cwd);}
    if let Some(dir)=std::env::var_os("LOCALAPPDATA"){bases.push(PathBuf::from(dir).join("OpPhilon"));}
    else if let Some(home)=std::env::var_os("HOME"){bases.push(PathBuf::from(home).join(".cache").join("opphilon"));}
    bases.push(std::env::temp_dir());
    let mut seen=Vec::new();
    let mut last=None;
    for base in bases{
        if seen.iter().any(|p:&PathBuf|p==&base){continue;}
        seen.push(base.clone());
        if !base.is_dir(){let _=std::fs::create_dir_all(&base);}
        match tempfile::Builder::new().prefix(".op-philon-").tempdir_in(&base){
            Ok(dir)=>return Ok(dir),
            Err(e)=>last=Some((base,e)),
        }
    }
    let (base,error)=last.unwrap_or_else(||(library.to_path_buf(),io::Error::other("没有可用的临时目录")));
    Err(io::Error::other(format!("无法创建房间服务临时文件，请让曲库目录或程序目录可写。最后尝试 {}：{error}",base.display())))
}
pub struct Server{
    listener:std::net::TcpListener,
    bot:Option<std::net::TcpListener>,
    #[cfg(feature="qq")]
    qq:Option<qq::Bot>,
    hub:Hub,
}
impl Server{
    pub fn bind(addr:SocketAddr,library:&Path)->io::Result<Self>{
        let listener=std::net::TcpListener::bind(addr)?;
        listener.set_nonblocking(true)?;
        let scratch=Arc::new(scratch(library)?);
        let catalog=Arc::new(catalog::load(library,scratch.path())?);
        Ok(Self{listener,bot:None,#[cfg(feature="qq")] qq:None,hub:Hub{packs:Arc::new(packs::index(&library.join("AssetsPacks"))?),accounts:None,qq_contact:None,filter:None,scratch,rooms:Default::default(),born:Instant::now(),
            catalog,slots:Arc::new(Semaphore::new(8))}})
    }
    pub fn addr(&self)->SocketAddr{self.listener.local_addr().unwrap()}
    pub fn uapis(mut self,key:Option<&str>)->io::Result<Self>{
        self.hub.filter=Some(Arc::new(moderation::Filter::new(key)?));Ok(self)
    }
    pub fn bot_addr(&self)->Option<SocketAddr>{self.bot.as_ref()?.local_addr().ok()}
    pub fn qq_contact(mut self, contact:QqContact)->io::Result<Self>{
        if self.hub.accounts.is_some() && !contact.is_empty(){
            contact.validate().map_err(io::Error::other)?;
            self.hub.qq_contact=Some(contact);
        }
        Ok(self)
    }
    #[cfg(feature="qq")]
    pub fn qq(mut self, config:QqConfig)->io::Result<Self>{
        if self.hub.accounts.is_some(){return Err(io::Error::other("请只启用一种 QQ 验证方式"));}
        let contact=config.contact.clone();
        self.qq=Some(qq::Bot::new(config)?);
        self.hub.accounts=Some(Arc::new(accounts::Accounts::embedded()));
        self.qq_contact(contact)
    }
    pub fn chartbot(mut self,addr:SocketAddr,key:&Path)->io::Result<Self>{
        if self.hub.accounts.is_some(){return Err(io::Error::other("请只启用一种 QQ 验证方式"));}
        if !addr.ip().is_loopback(){return Err(io::Error::other("ChartBot 只允许回环地址"));}
        let listener=std::net::TcpListener::bind(addr)?;
        listener.set_nonblocking(true)?;
        self.hub.accounts=Some(Arc::new(accounts::Accounts::open(key)?));
        self.bot=Some(listener);
        Ok(self)
    }
    pub fn mount(mut self,path:&Path)->io::Result<Self>{
        if !path.exists(){return Err(io::Error::other("找不到指定的 AssetsPack"));}
        self.hub.packs=Arc::new(packs::index(path)?);
        Ok(self)
    }
    pub fn songs(&self)->usize{self.hub.catalog.len()+self.hub.packs.len()}
    pub async fn serve(self)->io::Result<()>{
        let addr=self.addr();
        let port=addr.port();
        let local=if addr.ip().is_unspecified(){
            format!("127.0.0.1:{port}")
        }else{
            addr.to_string()
        };
        let songs=self.songs();
        let verify=if self.hub.accounts.is_some(){
            "已启用（进房前需要完成 QQ 配对）"
        }else{
            "未启用（访客模式）"
        };
        let page=format!(r#"<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>OpPhilon 联机服务器</title>
<style>
:root{{color-scheme:dark}}
body{{margin:0;background:#111317;color:#e9edf4;font:16px/1.7 system-ui,"Microsoft YaHei",sans-serif}}
main{{max-width:760px;margin:8vh auto;padding:32px;border:1px solid #2b313c;border-radius:14px;background:#171a21}}
h1{{margin:0 0 20px;font-size:28px}}
code{{padding:2px 6px;border-radius:5px;background:#252b36;color:#9fd4ff}}
p{{margin:14px 0}}
.hint{{color:#9aa6b8}}
</style></head>
<body><main>
<h1>OpPhilon 联机服务器正在运行</h1>
<p>这个端口是给游戏客户端连接用的，<strong>不是网页游戏</strong>；在浏览器里打开只会看到这个状态页。</p>
<p><strong>游戏里怎么连：</strong>打开 OpPhilon 的「多人联机」，服务器地址直接填写<br>
<code>{local}</code>（同一台电脑）或 <code>这台电脑的局域网IP:{port}</code>（其他电脑）。<br>
不要填写 <code>ws://</code> 或 <code>/v1/room</code>，客户端会自动补全协议和路径。</p>
<p>当前曲库：{songs} 项。登录验证：{verify}。</p>
<p class="hint">关闭启动服务器的黑色窗口后，这个页面也会消失。</p>
</main></body></html>"#);
        let listen=tokio::net::TcpListener::from_std(self.listener)?;
        if let Some(filter)=self.hub.filter.clone(){
            tokio::spawn(async move { filter.refresh_quota().await; });
        }
        let router=Router::new()
            .route("/",get({
                let page=page;
                move||{let page=page.clone();async move{Html(page)}}
            }))
            .route("/health",get(||async{"ok"}))
            .route("/v1/room",get(connection::upgrade))
            .route("/v1/upload/{code}/{ticket}",put(files::upload))
            .route("/v1/charts/{code}/{revision}/{key}/{part}",get(files::download));
        #[cfg(feature="qq")]
        let (router,_gateway)=if let Some(bot)=self.qq {bot.attach(router,self.hub.clone())}else{(router,None)};
        let router=router.with_state(self.hub.clone());
        let mut tick=tokio::time::interval(Duration::from_millis(200));
        let serve=std::future::IntoFuture::into_future(axum::serve(listen,router.into_make_service_with_connect_info::<SocketAddr>()));
        let private=accounts::serve(self.bot,self.hub.clone());
        tokio::pin!(private);
        tokio::pin!(serve);
        loop{tokio::select!{
            _=tick.tick()=>self.hub.cleanup(),
            result=&mut private=>return result,
            result=&mut serve=>return result,
        }}
    }
    pub fn background(self)->io::Result<Running>{
        let addr=self.addr();
        let runtime=tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        let (stop,rx)=oneshot::channel();
        std::thread::Builder::new().name("room-server".into()).spawn(move||{
            runtime.block_on(async move{
                tokio::select!{_=rx=>{},result=self.serve()=>if let Err(e)=result{eprintln!("房间服务已停止  {e}");}}
            });
        })?;
        Ok(Running{addr,_stop:stop})
    }
}
/// Dropping the in-app host shuts down its listener and removes private files.
pub struct Running{pub addr:SocketAddr,_stop:oneshot::Sender<()>}

#[cfg(test)] mod tests;
