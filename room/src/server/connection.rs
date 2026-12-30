use super::*;
use axum::extract::ws::{WebSocket,Message,WebSocketUpgrade};
use tokio::sync::broadcast;
use std::time::Duration;
use tokio::time::timeout;
use futures_util::{stream::FuturesUnordered,StreamExt};

pub(super) struct Seat{
    pub subject:Option<String>,
    pub token:String,
    pub connection:u128,
    pub expire_at:Option<u64>,
}
struct Login{
    code:String,
    id:Id,
    connection:u128,
    updates:broadcast::Receiver<Reply>,
    welcome:Reply,
}
fn code(rooms:&Rooms)->String{
    const ABC:&[u8]=b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    loop{
        let s=(0..6).map(|_|ABC[usize::from(rand::random::<u8>())%ABC.len()] as char).collect();
        if !rooms.contains_key(&s){return s;}
    }
}
fn login(hub:&Hub,req:Request)->Result<Login,String>{
    let now=hub.now();
    let mut rooms=hub.lock();
    let connection=rand::random();
    let (key,id,token)=match req{
        Request::Enter{version,create,code:raw,name,avatar,login}=>{
            if version!=PROTOCOL{return Err("联机版本不同，请更新客户端".into());}
            let subject=if let Some(auth)=&hub.accounts{
                let subject=auth.account(login.as_deref().unwrap_or(""),now).ok_or("登录已失效")?;
                if rooms.values().any(|r|r.seats.values().any(|s|s.subject.as_ref()==Some(&subject))){
                    return Err("该账号已在房间内，请先退出或在 Bot 撤销登录".into());
                }
                Some(subject)
            }else{None};
            if let Some(mode)=create{
                if rooms.len()>=128{return Err("房间数量已达上限".into());}
                let key=if raw.trim().is_empty(){code(&rooms)}else{room_code(&raw)?};
                if rooms.contains_key(&key){return Err("房间码已被占用，请换一个".into());}
                if let (Some(auth),Some(sub))=(&hub.accounts,&subject)&&!auth.charge_room(sub,now){
                    return Err("创建房间过于频繁，请稍后再试".into());
                }
                let mut live=Live::new(key.clone(),mode);
                let id=live.game.join(name,avatar)?;
                let token=live.attach(id,connection,subject);
                rooms.insert(key.clone(),live);
                (key,id,token)
            }else{
                let key=room_code(&raw)?;
                let live=rooms.get_mut(&key).ok_or("找不到房间，请检查房间码和服务器")?;
                let id=live.game.join(name,avatar)?;
                let token=live.attach(id,connection,subject);
                (key,id,token)
            }
        }
        Request::Resume{version,code,token} if version==PROTOCOL=>{
            let live=rooms.get_mut(&code).ok_or("房间已解散")?;
            let id=live.authorized(&token).ok_or("席位已过期")?;
            let seat=live.seats.get_mut(&id).unwrap();
            if seat.expire_at.is_some_and(|t|now>=t){return Err("席位已过期".into());}
            seat.connection=connection;
            seat.expire_at=None;
            live.game.connected(id,true);
            (code,id,token)
        }
        _=>return Err("请先进入房间".into()),
    };
    let live=rooms.get_mut(&key).unwrap();
    live.notify();
    let welcome=Reply::Welcome{id,token,room:live.game.room.clone(),history:live.history.snapshot(),moderated:hub.filter.is_some(),
        catalog:hub.catalog.iter().map(|c|c.pick.clone()).chain(hub.packs.iter().map(|s|s.pick.clone())).collect(),now_ms:hub.now()};
    Ok(Login{code:key,id,connection,updates:live.updates.subscribe(),welcome})
}
async fn send(ws:&mut WebSocket,reply:&Reply)->Result<(),()>{
    let msg=serde_json::to_string(reply).map_err(|_|())?;
    timeout(Duration::from_secs(5),ws.send(Message::Text(msg.into()))).await.map_err(|_|())?.map_err(|_|())
}
pub(super) async fn upgrade(State(hub):State<Hub>,axum::extract::ConnectInfo(addr):axum::extract::ConnectInfo<SocketAddr>,headers:HeaderMap,ws:WebSocketUpgrade)->Response{
    // These endpoints are for native clients. Do not let an arbitrary web
    // page issue commands on a LAN room on behalf of a visiting browser.
    if headers.contains_key("origin"){return StatusCode::FORBIDDEN.into_response();}
    ws.max_message_size(16*1024).max_frame_size(16*1024).on_upgrade(move|ws|session(hub,ws,addr))
}

async fn authorize(hub:&Hub,ws:&mut WebSocket,request:&mut Request,addr:SocketAddr)->Result<(),String>{
    let Some(auth)=&hub.accounts else{return Ok(());};
    let Request::Enter{version,login,..}=request else{return Ok(());};
    if *version!=PROTOCOL{return Err("联机版本不同，请更新客户端".into());}
    if login.as_ref().is_some_and(|s|auth.account(s,hub.now()).is_some()){return Ok(());}
    let (code,mut step)=auth.challenge(addr.ip(),hub.now())?;
    let pair=|confirmation|Reply::Pair{code:code.clone(),confirmation,contact:hub.qq_contact.clone()};
    send(ws,&pair(None)).await.map_err(|_|"无法发送配对码")?;
    let expire=tokio::time::sleep(Duration::from_secs(180));tokio::pin!(expire);
    loop{
        tokio::select!{
            _=&mut expire=>return Err("登录配对已过期".into()),
            msg=ws.recv()=>{
                match msg{
                    Some(Ok(Message::Text(t)))=>match serde_json::from_str(&t){
                        Ok(Request::Ping(sent))=>send(ws,&Reply::Pong{sent,now_ms:hub.now()}).await.map_err(|_|"连接已关闭")?,
                        _=>return Err("已取消登录".into()),
                    },
                    Some(Ok(Message::Pong(_)|Message::Ping(_)))=>continue,
                    _=>return Err("已取消登录".into()),
                }
            }
            changed=step.changed()=>{
                changed.map_err(|_|"登录配对已过期")?;
                let next=step.borrow_and_update().clone();
                match next{
                    accounts::Step::Claimed(pin)=>send(ws,&pair(Some(pin))).await.map_err(|_|"连接已关闭")?,
                    accounts::Step::Confirmed(token)=>{
                        let uid=auth.public_uid(&token,hub.now()).ok_or("登录已失效")?;
                        *login=Some(token.clone());
                        send(ws,&Reply::Account{uid,login:token}).await.map_err(|_|"连接已关闭")?;
                        return Ok(());
                    }
                    accounts::Step::Denied=>return Err("登录已取消或超过确认次数".into()),
                    _=>{}
                }
            }
        }
    }
}

async fn command(hub:&Hub,login:&Login,revision:u64,round:u64,action:Action)->Result<(),&'static str>{
    let mut package=None;
    let action=match action{
        Action::Choose(ref pick) if matches!(pick.source,Source::Pack{..}|Source::Local{..})=>{
            if let Some(asset)=hub.packs.iter().find(|c|c.matches(&pick.source)).cloned(){
                {
                    let rooms=hub.lock();
                    let live=rooms.get(&login.code).ok_or("房间已解散")?;
                    let r=&live.game.room;
                    if !live.owns(login)||r.revision!=revision||r.round!=round||r.picker!=login.id||r.phase!=Phase::Lobby{
                        return Err("不在本轮选曲状态");
                    }
                }
                let _slot=hub.slots.try_acquire().map_err(|_|"服务器繁忙")?;
                let scratch=hub.scratch.path().to_path_buf();
                let file=tokio::task::spawn_blocking(move||asset.materialize(&scratch)).await
                    .map_err(|_|"资源读取中断")?.map_err(|_|"无法从 AssetsPack 读取所选难度")?;
                // Developer catalogs may use WAV while release chapters use
                // OGG. Publish one authoritative version for everyone,
                // including the picker. Each client still verifies its files.
                let choice=Action::Choose(file.pick.clone());
                package=Some(Arc::new(file));choice
            }else if matches!(pick.source,Source::Pack{..}){return Err("服务器缺少此谱面");}
            else{action}
        }
        other=>other,
    };
    let mut rooms=hub.lock();
    let live=rooms.get_mut(&login.code).ok_or("房间已解散")?;
    if !live.owns(login){return Err("连接已经失效");}
    let canonical=|pick:Pick|->Result<Pick,&'static str>{
        if let Source::Server(_)=pick.source{
            return hub.catalog.iter().find(|p|p.pick.source==pick.source)
                .map(|p|p.pick.clone()).ok_or("找不到服务器曲目");
        }
        Ok(pick)
    };
    let action=match action{
        Action::Choose(p)=>Action::Choose(canonical(p)?),
        Action::Propose(p) if matches!(p.source,Source::Pack{..})=>Action::Propose(
            hub.packs.iter().find(|v|v.matches(&p.source)).ok_or("找不到对应分包")?.pick.clone()),
        Action::Propose(p)=>Action::Propose(canonical(p)?),
        a=>a,
    };
    live.game.act(login.id,revision,round,action,hub.now())?;
    if live.game.room.revision!=revision{live.relay=package;}
    live.notify();
    Ok(())
}
impl Live{
    fn owns(&self,login:&Login)->bool{
        self.seats.get(&login.id).is_some_and(|seat|seat.connection==login.connection)
    }
    fn publish_chat(&mut self,id:Id,text:String)->Result<(),&'static str>{
        let entry=self.history.publish(&self.game.room,id,text)?;
        let _=self.updates.send(Reply::Log(vec![entry]));
        Ok(())
    }
}
async fn moderate(filter:Arc<moderation::Filter>,text:String)->Result<String,&'static str>{
    filter.check(&text).await?;
    Ok(text)
}
async fn session(hub:Hub,mut ws:WebSocket,addr:SocketAddr){
    let Ok(Some(Ok(Message::Text(first))))=timeout(Duration::from_secs(6),ws.recv()).await else{return;};
    let Ok(mut req)=serde_json::from_str(&first) else{return;};
    let verified=authorize(&hub,&mut ws,&mut req,addr).await;
    let mut login=match verified.and_then(|_|login(&hub,req)){
        Ok(s)=>s,Err(e)=>{let _=send(&mut ws,&Reply::Closed(e)).await;return;}
    };
    let mut left=false;
    if send(&mut ws,&login.welcome).await.is_ok(){
        let idle=tokio::time::sleep(Duration::from_secs(12));tokio::pin!(idle);
        let mut bucket=hub.now()/1000;
        let mut commands=0;
        // One in-flight review per connection. Never hold the rooms mutex
        // or delay state, score or heartbeat messages on a third-party API.
        let mut checking=FuturesUnordered::new();
        loop{
            let reply=tokio::select!{
                _=&mut idle=>break,
                Some(verdict)=checking.next(),if !checking.is_empty()=>{
                    let mut rooms=hub.lock();
                    let Some(live)=rooms.get_mut(&login.code).filter(|l|l.owns(&login)) else{break;};
                    let verdict:Result<String,&'static str>=verdict;
                    match verdict.and_then(|text|live.publish_chat(login.id,text)){
                        Ok(())=>continue,
                        Err(e)=>Reply::ChatRejected(e.into())
                    }
                }
                msg=login.updates.recv()=>{
                    if !hub.lock().get(&login.code).is_some_and(|live|live.owns(&login)){
                        let _=send(&mut ws,&Reply::Closed("登录已撤销或连接已替换".into())).await;break;
                    }
                    match msg{Ok(reply)=>reply,Err(_)=>break}
                }
                incoming=ws.recv()=>{
                    let bytes=match incoming{
                        Some(Ok(Message::Text(msg)))=>msg,
                        Some(Ok(Message::Ping(_)|Message::Pong(_)))=>continue,
                        _=>break,
                    };
                    idle.as_mut().reset(tokio::time::Instant::now()+Duration::from_secs(12));
                    let sec=hub.now()/1000;
                    if bucket!=sec{bucket=sec;commands=0;}
                    commands+=1;
                    if commands>64{break;}
                    match serde_json::from_str(&bytes){
                        Ok(Request::Ping(sent))=>Reply::Pong{sent,now_ms:hub.now()},
                        Ok(Request::Leave)=>{left=true;break;}
                        Ok(Request::Chat(text))=>{
                            if !checking.is_empty(){
                                Reply::ChatRejected("上一条消息仍在审核".into())
                            }else{
                                let mut rooms=hub.lock();
                                let Some(live)=rooms.get_mut(&login.code).filter(|l|l.owns(&login)) else{break;};
                                match live.history.validate(&live.game.room,login.id,&text){
                                    Ok(clean)=>{
                                        if let Some(filter)=hub.filter.clone(){
                                            checking.push(moderate(filter,clean));
                                            continue;
                                        }
                                        match live.publish_chat(login.id,clean){
                                            Ok(())=>continue,
                                            Err(e)=>Reply::ChatRejected(e.into())
                                        }
                                    }
                                    Err(e)=>Reply::ChatRejected(e.into())
                                }
                            }
                        }
                        Ok(Request::Act{revision,round,action})=>match command(&hub,&login,revision,round,action).await{
                            Ok(())=>continue,
                            Err(msg)=>Reply::Rejected(msg.into()),
                        },
                        _=>break,
                    }
                }
            };
            if send(&mut ws,&reply).await.is_err(){break;}
        }
    }
    let mut rooms=hub.lock();
    if let Some(live)=rooms.get_mut(&login.code)&&live.owns(&login){
        let id=login.id;
        if left{
            live.remove(id,hub.now());
        }else{
            live.game.connected(id,false);
            live.seats.get_mut(&id).unwrap().expire_at=Some(hub.now()+15_000);
        }
        live.notify();
        if live.seats.is_empty(){rooms.remove(&login.code);}
    }
}
