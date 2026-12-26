//! Font management uses its own preview atlas until Apply is pressed.
use super::*;
use crate::typeface::{self,Family};
use file_picker::Picker;
use motion::Scroll;
use std::{path::PathBuf,sync::mpsc::{self,Receiver,TryRecvError}};

const LANE:Plate=Plate::top(202.,185.,550.,510.);
const PREVIEW:Plate=Plate::top(784.,185.,718.,510.);
const ROW:f32=102.;

#[derive(Default)]
pub(super) struct FontMenu {
    ids:Vec<String>,
    selected:usize,
    preview:Option<ui::fonts::Fonts>,
    scroll:Scroll,
    picker:Picker,
    pending:Option<Receiver<Result<String,String>>>,
    message:String,
    confirm:bool,
}

impl FontMenu {
    fn refresh(&mut self,id:&str) {
        self.ids=typeface::installed();
        let index=self.ids.iter().position(|v|v==id).unwrap_or_default();
        self.select(index);
        self.scroll.teleport((index as f32*ROW).min(self.range()));
    }

    fn range(&self)->f32 {(self.ids.len() as f32*ROW-LANE.h).max(0.)}

    fn select(&mut self,index:usize) {
        self.selected=index;
        self.confirm=false;
        self.message.clear();
        self.preview=match Family::load(&self.ids[index]) {
            Ok(family)=>Some(ui::fonts::Fonts::with_family(family)),
            Err(e)=>{self.message=e;None}
        };
        let y=index as f32*ROW;
        let target=self.scroll.target().clamp(y+ROW-LANE.h,y);
        self.scroll.to(target.clamp(0.,self.range()));
    }

    pub(super) fn import(&mut self,path:PathBuf) {
        if self.pending.is_some(){return;}
        let (tx,rx)=mpsc::channel();
        self.pending=Some(rx);
        self.message="正在导入字体…".into();
        std::thread::spawn(move ||{let _=tx.send(typeface::install(&path));});
    }

    fn poll(&mut self) {
        let Some(rx)=&self.pending else{return;};
        let result=match rx.try_recv(){
            Ok(result)=>result,
            Err(TryRecvError::Empty)=>return,
            Err(TryRecvError::Disconnected)=>Err("字体导入中断".into()),
        };
        self.pending=None;
        match result {
            Ok(id)=>{
                self.refresh(&id);
                self.message="导入完成，点击「应用字体」启用。".into();
            }
            Err(e)=>self.message=format!("导入失败。{e}"),
        }
    }

    fn list(&mut self,current:&str,interactive:bool) {
        let limit=self.range();
        let dt=get_frame_time();
        let mut choose=None;
        if interactive {
            if limit>0. && pressed() && LANE.contains(pointer_start()){self.scroll.start();}
            if self.scroll.tracking {
                if drag().y!=0.{self.scroll.drag(-drag().y,dt,limit);}
                if released()||!down(){self.scroll.release(limit,0.22,ROW);}
            }
            let by=step();
            if by!=0 {choose=Some((self.selected as i32+by).clamp(0,self.ids.len() as i32-1) as usize);}
        }
        self.scroll.tick(dt);
        LANE.fill(a(BLACK,0.49));
        clip_rows(LANE.y,LANE.y+LANE.h,||{
            for (i,id) in self.ids.iter().enumerate() {
                let y=LANE.y+i as f32*ROW-self.scroll.pos;
                if y+ROW<=LANE.y || y>=LANE.y+LANE.h {continue;}
                let row=LANE.row(y,ROW-2.);
                let active=self.selected==i;
                let color=if active {INK} else {WHITE};
                if active {row.fill(WHITE);}
                else if row.hover(){row.fill(a(WHITE,0.1));}
                trimmed(typeface::label(id),row.x+32.,row.cy()-12.,30.,371.,color);
                let kind=match id.as_str(){
                    typeface::NOTO=>"默认字体",typeface::CLASSIC=>"原版字体",_=>"自定义字体",
                };
                label(kind,row.x+27.,row.cy()+25.,18.,a(color,0.7));
                if id==current {right("使用中",row.x+row.w-38.,row.cy(),21.,if active{INK}else{CYAN_LIGHT});}
                if interactive && activated(|p|LANE.contains(p)&&row.contains(p)){choose=Some(i);}
            }
        });
        if let Some(i)=choose && i!=self.selected { self.select(i); }
    }

    fn sample(&mut self) {
        let panel=PREVIEW;
        panel.shadow(14.,0.28);
        panel.fill(a(BLACK,0.60));
        let id=&self.ids[self.selected];
        let x=panel.cx();
        let name=typeface::label(id);
        middle(name,x+44.,248.,29.,552.,a(WHITE,0.9));
        let rule=panel.row(294.,1.5).col(68.,panel.w-136.);
        rule.fill(a(WHITE,0.30));
        if let Some(fonts)=&mut self.preview {
            for (line,dx,y,sz,role) in [
                ("音符与节奏",20.,375.,63.,1),
                ("Perfect   /   Max Combo",7.,459.,29.,0),
                ("0987654",-13.,542.,66.,2),
                ("春夏秋冬   Aa Bb Cc   100.00%",-34.,626.,25.,0),
            ] {
                fonts.draw(line,vec2(x+dx,y),sz,569.,0.5,role,WHITE,0.);
            }
        }else{
            center("无法预览此字体",x,477.,31.,WHITE);
        }
    }
}

impl App {
    pub(super) fn open_fonts(&mut self) {
        self.fonts=FontMenu::default();
        self.fonts.refresh(&self.cfg.font);
        self.sound("Tap1");
        self.go(FontsPage);
    }

    pub(super) fn font_screen(&mut self) {
        self.fonts.poll();
        let song=&self.db.songs[self.lib.song];
        menu_bg(song.backdrop(self.lib.diff),0.55,self.grid_time(),0.76);
        let f=&mut self.fonts;
        if f.picker.active() {
            if let Some(path)=f.picker.show("选择要导入的字体"){f.import(path);}
            return;
        }
        let busy=f.pending.is_some();
        let interactive=!busy&&!f.confirm;
        let header=Plate::top(202.,top()+8.33,412.,93.33);
        header.fill(a(BLACK,0.83));
        label("界面字体",header.x+37.,header.cy(),34.,WHITE);
        right(&format!("{:02} / {:02}",f.selected+1,f.ids.len()),header.x+376.,header.cy(),21.,a(WHITE,0.75));
        let import=Plate::top(621.,header.y,230.,header.h);
        import.fill(if interactive&&import.hover(){WHITE}else{a(BLACK,0.83)});
        import.caption(if busy{"正在导入"}else{"+  导入字体"},26.,
                       if interactive&&import.hover(){INK}else{WHITE});
        right("字体预览",PREVIEW.left(PREVIEW.y)+PREVIEW.w-13.,header.cy(),26.,WHITE);
        f.list(&self.cfg.font,interactive);
        f.sample();
        let current=f.ids[f.selected]==self.cfg.font;
        let can_remove=!current && f.selected>=2;
        let remove=Plate::new(109.,746.,235.,76.);
        let apply=Plate::new(1036.,746.,336.,76.);
        if f.selected>=2 {
            remove.fill(a(BLACK,if can_remove && remove.hover(){0.88}else{0.54}));
            remove.caption("删除字体",26.,a(WHITE,if can_remove{1.}else{0.42}));
        }
        let enabled=interactive && !current && f.preview.is_some();
        apply.fill(a(WHITE,if enabled {1.}else{0.72}));
        apply.caption(if current{"使用中"}else{"应用字体"},29.,INK);
        if !f.message.is_empty(){
            middle(&f.message,689.,784.,24.,618.,WHITE);
        }else if current&&f.selected>=2{
            middle("如需删除，请先切换到其他字体。",689.,784.,22.,610.,a(WHITE,0.8));
        }
        let hint=if crate::mobile::available(){"将字体放入应用目录下的 Fonts 文件夹，再点「导入字体」"}
            else{"拖入字体或点击「导入字体」    ·    TTF / OTF / TTC / OTC / ZIP"};
        middle(hint,747.,bottom()-40.,21.,1200.,a(WHITE,0.79));

        if f.confirm {
            full_rect(a(BLACK,0.7));
            Plate::new(367.,269.,866.,359.).fill(INK);
            center("删除已导入的字体？",800.,351.,35.,WHITE);
            middle(typeface::label(&f.ids[f.selected]),800.,430.,27.,690.,WHITE);
            if button("取消",471.,506.,300.,73.,false)||escape(){f.confirm=false;}
            else if button("删除",829.,506.,300.,73.,true) {
                f.confirm=false;
                match typeface::remove(&f.ids[f.selected]){
                    Ok(())=>f.refresh(&self.cfg.font),Err(e)=>f.message=e,
                }
            }
            return;
        }
        if back()&&!busy {
            self.fonts=FontMenu::default();
            self.sound("Tap2");
            self.go(Settings);
            return;
        }
        if !interactive{return;}
        if let Some(path)=macroquad::input::get_dropped_files().into_iter().find_map(|item|item.path) {
            f.import(path);
        }else if import.clicked() {
            match f.picker.open("导入字体",&["ttf","otf","ttc","otc","zip"],typeface::mobile_files,
                                "请将字体放入应用的 Fonts 文件夹后重试。"){
                Ok(Some(file))=>f.import(file),Ok(None)=>{},Err(msg)=>f.message=msg,
            }
        }else if can_remove&&remove.clicked(){
            f.confirm=true;
        }else if enabled && (apply.clicked()||key(KeyCode::Enter)) && let Some(preview)=&f.preview {
            let selected=f.ids[f.selected].clone();
            let family=preview.family.clone();
            let previous=std::mem::replace(&mut self.cfg.font,selected);
            match self.try_save() {
                Ok(())=>{
                    ui::set_font(family);
                    self.fonts.message="字体已应用".into();
                    self.sound("Tap1");
                }
                Err(e)=>{
                    self.cfg.font=previous;
                    self.fonts.message=format!("无法保存字体设置。{e}");
                }
            }
        }
    }
}
