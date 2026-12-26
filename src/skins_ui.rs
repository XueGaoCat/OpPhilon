use super::*;
use motion::{Scroll,LIST_STEP};
use crate::skin::{self,Info,Skin};
use std::{path::PathBuf,sync::mpsc};

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
fn pick_skin_pack()->Option<PathBuf>{
    rfd::FileDialog::new().set_title("导入 Phira 材质包")
        .add_filter("Phira 材质包",&["zip","respack","phira"]).pick_file()
}
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
fn pick_skin_pack()->Option<PathBuf>{None}

#[derive(Default)]
pub struct Skins {
    rows:Vec<(String,Info)>, selected:usize, scroll:Scroll,
    preview:Option<Skin>, pending:Option<mpsc::Receiver<Result<String,String>>>,
    status:String, delete:bool, beat:f64, origin:Option<Scene>,
}
const ACTIVE_Y:f32=360.9;
const LANE:Plate=Plate::top(225.,0.,563.,H);
const TOOLBAR:Plate=Plate::top(221.5,8.33,567.,93.33);
impl Skins {
    fn refresh(&mut self, id:Option<&str>){
        self.rows=skin::installed();
        let i=id.and_then(|id|self.rows.iter().position(|p|p.0==id)).map_or(0,|i|i+1);
        self.select(i);
        self.scroll.teleport(i as f32*LIST_STEP);
    }
    fn id(&self)->Option<&str>{self.selected.checked_sub(1).and_then(|i|self.rows.get(i)).map(|p|p.0.as_str())}
    fn select(&mut self,i:usize){
        self.selected=i.min(self.rows.len());
        self.scroll.to(self.selected as f32*LIST_STEP);
        self.preview=None;
        self.delete=false;
        self.status.clear();
        if let Some(i)=self.id(){match Skin::load(i){Ok(s)=>self.preview=Some(s),Err(e)=>self.status=format!("无法预览：{e}")}}
    }
    pub(crate) fn import(&mut self,path:PathBuf){
        if self.pending.is_some(){return;}
        let (tx,rx)=mpsc::channel();
        self.pending=Some(rx);
        self.status="正在检查和安装材质包…".into();
        self.delete=false;
        std::thread::spawn(move || {let _=tx.send(skin::install(&path));});
    }
    pub(crate) fn smoke_import_done(&self)->bool{self.pending.is_none()}
    fn poll(&mut self){
        let Some(rx)=&self.pending else{return;};
        let result=match rx.try_recv(){
            Ok(v)=>v,Err(mpsc::TryRecvError::Empty)=>return,
            Err(mpsc::TryRecvError::Disconnected)=>Err("导入中断".into())
        };
        self.pending=None;
        match result{
            Ok(id)=>{self.refresh(Some(&id));self.status="已导入。点击「应用材质」即可启用。".into();}
            Err(e)=>self.status=format!("导入失败：{e}"),
        }
    }
}
impl App {
    pub fn open_skins(&mut self){
        self.skins.refresh(self.cfg.skin.as_deref());
        self.skins.origin=Some(self.scene);
        self.go(SkinsPage);
    }
    pub fn skin_screen(&mut self){
        self.skins.poll();
        let end=self.skins.pending.is_none();
        let drop=macroquad::input::get_dropped_files().into_iter().find_map(|f|f.path);
        let song=&self.db.songs[self.lib.song];
        menu_bg(song.backdrop(self.lib.diff),0.43,self.grid_time(),1.);
        if back(){
            if self.skins.delete{self.skins.delete=false;}
            else if end{
                self.skins.preview=None;
                let origin=self.skins.origin.take().unwrap_or(Settings);
                self.go(origin);
            }
            return;
        }
        if end && let Some(path)=drop {self.skins.import(path);}
        let p=&mut self.skins;
        let busy=p.pending.is_some();
        let interactive=!busy&&!p.delete;
        let (y0,y1)=(top(),bottom());
        let in_lane=|v:Vec2|v.y>y0+105.&&v.y<y1&&LANE.left(v.y)<=v.x&&v.x<LANE.left(v.y)+LANE.w;
        let max=p.rows.len() as f32*LIST_STEP;
        let mut choose=None;
        let dt=get_frame_time();
        if interactive{
            if pressed()&&in_lane(pointer_start()){p.scroll.start();}
            if p.scroll.tracking{
                if drag().y!=0.{p.scroll.drag(-drag().y,dt,max);}
                if released()||!down(){
                    p.scroll.release(max,0.26,LIST_STEP);
                    choose=Some((p.scroll.target()/LIST_STEP).round() as usize);
                }
            }
            let by=step();
            if by!=0{choose=Some((p.selected as i32+by).clamp(0,p.rows.len() as i32) as usize);}
            if key(KeyCode::Home){choose=Some(0);}
            if key(KeyCode::End){choose=Some(p.rows.len());}
        }
        p.scroll.tick(dt);
        LANE.row(y0,y1-y0).fill(a(BLACK,0.17));
        let pos=p.scroll.pos/LIST_STEP;
        for above in [true,false]{
            let (start,end,origin)=if above{(y0,ACTIVE_Y-60.,ACTIVE_Y-18.33)}else{(ACTIVE_Y+60.,y1,ACTIVE_Y+18.33)};
            clip_rows(start,end,||{
                let first=(pos+(start-origin)/LIST_STEP-0.5).ceil().max(0.) as usize;
                let last=(pos+(end-origin)/LIST_STEP+0.5).ceil().max(0.) as usize;
                for i in first..last.min(p.rows.len()+1){
                    let d=i as f32-pos;
                    if i==p.selected&&d.abs()<0.24{continue;}
                    let y=origin+d*LIST_STEP;
                    let row=LANE.row(y-LIST_STEP*0.5,LIST_STEP);
                    let inside=|v:Vec2|in_lane(v)&&(start..end).contains(&v.y)&&row.contains(v);
                    if interactive&&inside(mouse()){row.fill(a(WHITE,0.09));}
                    let (id,name)=if i==0{(None,"OpPhilon 默认")}else{let (id,info)=&p.rows[i-1];(Some(id.as_str()),info.name.as_str())};
                    trimmed(name,(row.x+44.).max(27.),y,30.,372.,WHITE);
                    if self.cfg.skin.as_deref()==id{right("使用中",row.x+515.,y,20.,CYAN_LIGHT);}
                    if interactive&&activated(inside){choose=Some(i);}
                }
            });
        }
        if let Some(i)=choose{
            if i!=p.selected{p.select(i);}
            else if !p.scroll.tracking{p.scroll.to(i as f32*LIST_STEP);}
        }
        let active=p.id()==self.cfg.skin.as_deref();
        let info=p.selected.checked_sub(1).and_then(|i|p.rows.get(i)).map(|(_,info)|info);
        let name=info.map_or("OpPhilon 默认",|i|i.name.as_str());
        let author=info.map_or("内置材质",|i|if i.author.is_empty(){"Phira 材质包"}else{&i.author});
        Plate::top(134.9,ACTIVE_Y-60.,585.,120.).fill(a(BLACK,0.57));
        trimmed(name,159.,ACTIVE_Y-15.,48.,382.,WHITE);
        trimmed(author,159.,ACTIVE_Y+31.5,24.,369.,WHITE);
        let badge=Plate::top(581.6,ACTIVE_Y-65.83,124.6,131.66);
        badge.shadow(15.,0.45);badge.fill(WHITE);
        center(&format!("{:02}",p.selected+1),badge.cx()+2.,ACTIVE_Y-8.,58.,INK);
        middle(if active{"使用中"}else{"材质"},badge.cx()+2.,ACTIVE_Y+28.,20.,98.,INK);

        // Same cover slot, title stripe and corner action as the song picker.
        let panel=library::cover_panel();
        panel.shadow(13.,0.36);
        panel.shade(color_u8!(20,35,49,255),color_u8!(11,17,25,255));
        let inner=panel.col(35.,panel.w-70.);
        let x=inner.left(250.)+15.;
        label("游玩预览",x,249.,22.,CYAN_LIGHT);
        fit(name,x,307.,44.,525.,WHITE);
        fit(&info.map_or("预览音符、长条和打击动画。".into(),|i|i.description.split_whitespace().collect::<Vec<_>>().join(" ")),x-15.,353.,22.,532.,a(WHITE,0.72));
        let t=if p.beat>0.&&get_time()-p.beat<0.85{(get_time()-p.beat) as f32}else{(self.page_time%1.75)*0.8};
        clip_rect(Rect::new(800.,392.,624.,199.),||{
            draw_line(802.,488.,1415.,488.,4.,a(WHITE,0.44));
            ui::shifted(vec2(22.,-87.),||Play::skin_preview(p.preview.as_ref(),self.cfg.hit_style,t));
        });
        let info_bar=Plate::top(688.45,649.1,698.4,65.83);
        info_bar.fill(a(BLACK,0.55));
        let audition=info_bar.col(0.,196.);
        audition.fill(if audition.hover()&&interactive{a(CYAN_LIGHT,0.24)}else{a(WHITE,0.09)});
        audition.caption("试听打击音",22.,WHITE);
        if interactive&&audition.clicked(){
            p.beat=get_time();
            if let Some(clip)=p.preview.as_ref().and_then(|s|s.sound(0)){self.audio.play_clip(clip,self.cfg.hits);}
            else{self.audio.fx("HitSong0",self.cfg.hits);}
        }
        fit(if p.status.is_empty(){if active{"当前使用中"}else{"尚未应用"}}else{&p.status},info_bar.x+226.,info_bar.cy(),22.,440.,a(WHITE,0.85));
        let apply_plate=Plate::top(canvas_right()-174.,bottom()-182.7,220.,125.);
        apply_plate.fill(a(WHITE,if !active&&interactive{if apply_plate.hover(){0.88}else{1.}}else{0.35}));
        middle(if active{"使用中"}else{"应用"},canvas_right()-85.,apply_plate.cy(),33.,148.,INK);
        let apply=interactive&&!active&&(apply_plate.clicked()||key(KeyCode::Enter));

        let bar=TOOLBAR.offset(0.,y0);
        bar.fill(a(BLACK,0.74));
        label("材质包",bar.x+25.,bar.cy()-15.,26.,WHITE);
        label(&format!("{:02} / {:02}",p.selected+1,p.rows.len()+1),bar.x+25.,bar.cy()+19.,17.,a(WHITE,0.70));
        let import_plate=bar.col(326.,127.);
        let remove_plate=bar.col(453.,114.);
        for (plate,icon,caption,enabled) in [(import_plate,"+",if busy{"导入中"}else{"导入"},interactive),(remove_plate,"−","删除",interactive&&p.id().is_some())]{
            if enabled&&plate.hover(){plate.fill(a(WHITE,0.12));}
            let c=a(WHITE,if enabled{1.}else{0.35});
            center(icon,plate.cx()+4.,plate.cy()-12.,34.,c);
            center(caption,plate.cx()+4.,plate.cy()+20.,17.,c);
        }
        let import=interactive&&import_plate.clicked();
        let remove=interactive&&p.id().is_some()&&remove_plate.clicked();
        right("PHIRA  /  LOCAL",canvas_right()-55.,y0+54.,21.,a(WHITE,0.8));
        fit(if crate::mobile::available(){"把 SkinPack.zip 放入应用数据目录，或点击导入"}else{"拖入 Phira 材质包 ZIP，或点击导入  ·  ↑ / ↓ 切换"},688.,bottom()-44.,20.,570.,a(WHITE,0.78));
        if !busy&&!p.delete{
            if import{
                if crate::mobile::available(){
                    match crate::skin::mobile_skin_pack(){
                        Ok(Some(path))=>p.import(path),
                        Ok(None)=>p.status="未找到材质包：请将 SkinPack.zip 放入应用数据目录后重试".into(),
                        Err(e)=>p.status=format!("导入失败：{e}"),
                    }
                }else if let Some(path)=pick_skin_pack(){
                    p.import(path);
                }
            }
            if apply&&!active{
                let next=p.id().map(str::to_owned);
                match skin::activate(next.as_deref()){
                    Ok(())=>{self.cfg.skin=next;p.status="材质已应用。".into();self.save();}
                    Err(e)=>self.skins.status=format!("无法应用：{e}"),
                }
            }
            if remove{self.skins.delete=true;cancel_pointer();}
        }
        if self.skins.delete {
            full_rect(a(BLACK,0.65));
            Plate::new(414.,277.,772.,346.).fill(INK);
            title("删除本地材质包？",514.,354.,42.,615.,WHITE);
            label("不会修改原 ZIP。正在使用时将切回默认。",511.,437.,24.,a(WHITE,0.75));
            if button("取消",492.,511.,248.,63.,false){self.skins.delete=false;}
            if button("确认删除",786.,511.,261.,63.,true)
                && let Some(id)=self.skins.id().map(str::to_owned){
                match skin::remove(&id){
                    Ok(())=>{
                        if self.cfg.skin.as_deref()==Some(&id){let _=skin::activate(None);self.cfg.skin=None;self.save();}
                        self.skins.refresh(self.cfg.skin.as_deref());self.skins.status="已删除材质包。".into();
                    }
                    Err(e)=>{self.skins.delete=false;self.skins.status=format!("删除失败：{e}");}
                }
            }
        }
    }
}
