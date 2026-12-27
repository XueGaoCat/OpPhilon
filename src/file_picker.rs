//! A common import path for the first-run asset screen and the in-game menus.
//! Nothing in the picker depends on an installed AssetsPack.
use super::*;
use motion::Scroll;
use search::{Search,ctrl};
use std::{cell::RefCell,path::PathBuf};

#[path="file_picker/files.rs"]
mod files;
#[path="file_picker/panel.rs"]
mod panel;
#[path="file_picker/check.rs"]
mod check;
use files::{Browser,Places,Order};
pub(crate) use files::Kind;

thread_local!{
    // Keep a separate last directory per type. Don't save private paths to
    // profile.json or let one type change another's initial location.
    static LAST:RefCell<[Option<PathBuf>;4]>=RefCell::default();
}

const PANEL:Plate=Plate::top(259.,55.,1278.,790.);
const SIDEBAR:f32=282.;
const LIST:Plate=Plate::top(259.-slant(228.)+SIDEBAR,283.,996.,455.);
const ROW:f32=65.;
const SHORTCUTS:usize=7;

#[derive(Default)]
pub(crate) struct Picker{panel:Option<Panel>}

struct Panel{
    browser:Browser,
    previous:Layout,
    search:Search,
    page:usize,
    scroll:Scroll,
    cursor:Option<usize>,
    native:bool,
    result:Option<Vec<PathBuf>>,
}

impl App{
    pub(super) fn import_overlay(&mut self)->bool{
        let Some(panel)=self.picker.panel.as_ref()else{return false;};
        let kind=panel.browser.kind;
        let song=&self.db.songs[self.lib.song];
        menu_bg(song.backdrop(self.lib.diff),0.53,self.grid_time(),0.72);
        if let Some(files)=self.picker.show(){
            self.sound("Tap1");
            match kind{
                Kind::Charts=>self.imports.start(crate::phira::Depot::custom(),files),
                Kind::Fonts=>self.fonts.import(files.into_iter().next().unwrap()),
                Kind::Skins=>self.skins.import(files.into_iter().next().unwrap()),
                Kind::Packs=>self.packs=files
            }
        }
        true
    }
}

impl Picker{
    pub(crate) fn active(&self)->bool{self.panel.is_some()}
    pub(crate) fn open(&mut self,kind:Kind){
        if self.active(){return;}
        let root=std::env::current_dir().unwrap_or_else(|_|PathBuf::from("."));
        let places=Places::new(root,kind,crate::mobile::available());
        let initial=LAST.with_borrow(|last|last[kind as usize].clone())
            .filter(|dir|places.allowed(dir))
            .unwrap_or_else(||places.shortcuts[0].1.clone());
        self.open_at(kind,places,initial);
        if cfg!(any(target_os="ios",target_os="macos",target_os="linux")){
            self.panel.as_mut().unwrap().system();
        }
    }
    fn open_at(&mut self,kind:Kind,places:Places,initial:PathBuf){
        let mut browser=Browser::new(kind,places);
        browser.visit(initial);
        self.panel=Some(Panel{browser,previous:layout(),search:Search::default(),
            page:0,scroll:Scroll::default(),cursor:None,native:false,result:None});
        set_layout(Layout::Wide);
        cancel_pointer();
        clear_input_queue();
    }

    pub(crate) fn show(&mut self)->Option<Vec<PathBuf>>{
        let panel=self.panel.as_mut()?;
        if panel.result.is_none(){panel.frame();}
        let files=panel.result.take()?;
        set_layout(panel.previous);
        self.panel=None;
        cancel_pointer();
        clear_input_queue();
        (!files.is_empty()).then_some(files)
    }
}

impl Panel{
    fn reset_rows(&mut self){
        self.scroll.teleport(0.);
        self.cursor=None;
    }
    fn visit(&mut self,dir:PathBuf){
        self.browser.visit(dir);
        self.search.clear();
        self.reset_rows();
    }
    fn system(&mut self){
        let kind=self.browser.kind;
        cancel_pointer();
        #[cfg(any(target_os="android",target_os="ios"))]
        {
            let folder=self.browser.places.root.join(kind.folder());
            match crate::mobile::documents::begin(&folder,&kind.native_extensions(),kind.multiple()){
                Ok(())=>self.native=true,
                Err(e)=>self.browser.error=e,
            }
        }
        #[cfg(any(windows,target_os="macos",target_os="linux"))]
        {
            let dialog=rfd::FileDialog::new().set_title(kind.title()).set_directory(&self.browser.dir)
                .add_filter(kind.title(),kind.extensions());
            let files=if kind.multiple(){dialog.pick_files().unwrap_or_default()}
                else{dialog.pick_file().into_iter().collect()};
            self.receive(Ok(files));
        }
    }
    fn receive(&mut self,files:Result<Vec<PathBuf>,String>){
        self.native=false;
        let files=match files{
            Ok(files)=>files,
            Err(e)=>{self.browser.error=e;return;}
        };
        if files.is_empty(){
            if cfg!(any(target_os="ios",target_os="macos",target_os="linux")){self.result=Some(vec![]);}
            return;
        }
        let kind=self.browser.kind;
        let mut accepted:Vec<_>=files.into_iter().filter(|path|kind.accepts(path)).collect();
        if accepted.is_empty(){
            self.browser.error=format!("请选择 {} 文件",kind.extensions().join(" / ").to_uppercase());
            return;
        }
        if !kind.multiple(){accepted.truncate(1);}
        if let Some(parent)=accepted[0].parent().filter(|p|self.browser.places.allowed(p)){
            LAST.with_borrow_mut(|last|last[kind as usize]=Some(parent.to_owned()));
        }
        if kind.multiple(){
            self.browser.chosen.extend(accepted);
            self.confirm();
        }else{self.result=Some(accepted);}
    }
    fn confirm(&mut self){
        if !self.browser.chosen.is_empty(){
            self.result=Some(std::mem::take(&mut self.browser.chosen).into_iter().collect());
        }
    }
    fn activate(&mut self,row:usize,confirm:bool){
        let Some(entry)=self.browser.at(row)else{return;};
        let path=entry.path.clone();
        if entry.folder{self.visit(path);return;}
        self.cursor=Some(row);
        if confirm{
            if !self.browser.kind.multiple(){self.browser.chosen.clear();}
            self.browser.chosen.insert(path);
            self.confirm();
        }else{self.browser.choose(path);}
    }
    fn frame(&mut self){
        full_rect(a(BLACK,0.31));
        PANEL.shadow(16.,0.26);
        PANEL.fill(a(color_u8!(18,24,33,255),0.96));
        if self.native{
            center("正在等待系统返回文件…",800.,437.,32.,WHITE);
            center("从云端读取或复制大文件可能需要一些时间",800.,492.,22.,a(WHITE,0.67));
            #[cfg(any(target_os="ios",target_os="android"))]
            if let Some(files)=crate::mobile::documents::poll(){self.receive(files);}
            return;
        }
        let kind=self.browser.kind;
        if self.browser.poll(&self.search.text){
            LAST.with_borrow_mut(|last|last[kind as usize]=Some(self.browser.dir.clone()));
        }

        let header=PANEL.row(55.,100.);
        header.fill(a(BLACK,0.32));
        header.col(0.,8.).fill(CYAN_LIGHT);
        title(kind.title(),header.x+40.,header.cy()-7.,35.,246.,WHITE);
        label(&format!("OPPHILON   /   {}",kind.folder().to_uppercase()),header.x+39.,header.cy()+28.,14.,CYAN_LIGHT);
        let formats=kind.extensions().join("    ").to_ascii_uppercase();
        fit(&formats,header.x+SIDEBAR+23.,header.cy()-12.,19.,510.,a(WHITE,0.9));
        let tip=match kind{
            Kind::Charts if crate::mobile::available()=>"散装谱面请同时选取配套音频和曲绘",
            Kind::Charts=>"支持多选   ·   散装谱面自动读取同目录音频和曲绘",
            Kind::Packs=>"首次使用请选择 Base 底包，可同时勾选多个章节",
            Kind::Fonts=>"选择一个字体文件或压缩包",
            Kind::Skins=>"选择一个 Phira 材质包"
        };
        fit(tip,header.x+SIDEBAR+21.,header.cy()+20.,18.,506.,a(WHITE,0.61));
        let old=self.search.text.clone();
        let typing=self.search.show(header.row(76.,58.).col(850.,395.),"搜索当前目录","搜索文件名");
        if old!=self.search.text{
            self.browser.filter(&self.search.text);
            self.reset_rows();
        }
        if !typing{
            if escape(){
                if self.search.text.is_empty(){self.result=Some(vec![]);return;}
                self.search.clear();self.browser.filter("");self.reset_rows();
            }
            let dropped:Vec<_>=macroquad::input::get_dropped_files().into_iter().filter_map(|item|item.path).collect();
            if !dropped.is_empty(){
                if dropped.len()==1&&dropped[0].is_dir(){self.visit(dropped[0].clone());}
                else{self.receive(Ok(dropped));}
                return;
            }
        }
        self.shortcuts(!typing);
        self.path_bar(!typing);
        self.columns(!typing);
        self.rows(!typing);
        self.footer(!typing);
    }
}
