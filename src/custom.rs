//! Local files stay independent of downloaded Phira charts and the official
//! library. The render thread only receives completed, validated songs.
use super::*;
use crate::{data::Song, phira::Depot};
use file_picker::Picker;
use std::{path::PathBuf,sync::mpsc::{self,Receiver,TryRecvError}};

const EXTENSIONS:&[&str]=&["pez","zip","pec","json","rpe","pgr"];

fn supported(path:&Path)->bool{
    let name=path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    !matches!(name.as_str(),"info.json"|"extra.json"|"line.json"|"connector.json"|"settings.json")
        && !name.ends_with("blockarealist.json")
        && path.extension().and_then(|s|s.to_str()).is_some_and(|ext|EXTENSIONS.iter().any(|x|x.eq_ignore_ascii_case(ext)))
}

fn mobile_charts()->Vec<PathBuf>{
    let Ok(root)=std::env::current_dir()else{return vec![];};
    let mut dirs=vec![root.clone()];
    if let Some(parent)=root.parent().filter(|p|p.ends_with("Documents")){dirs.push(parent.to_owned());}
    let mut files=vec![];
    for root in dirs{
        for dir in [root.clone(),root.join("Charts")]{
            for item in fs::read_dir(&dir).into_iter().flatten().flatten(){
                let path=item.path();
                let name=item.file_name().to_string_lossy().to_ascii_lowercase();
                if item.file_type().is_ok_and(|t|t.is_file())&&supported(&path)
                    && (dir!=root||name.ends_with(".pez")||name.ends_with(".pec")||name.starts_with("chart")){
                    files.push(path);
                }
            }
        }
    }
    files.sort();
    files
}

#[derive(Default)]
pub(super) struct Imports{
    picker:Picker,
    worker:Option<Receiver<Result<Song,String>>>,
    total:usize,
    done:usize,
    added:usize,
    last:Option<usize>,
    errors:Vec<String>,
}

impl Imports{
    pub(super) fn start(&mut self,depot:Depot,files:Vec<PathBuf>){
        if files.is_empty() || self.worker.is_some(){return;}
        let (tx,rx)=mpsc::channel();
        *self=Self{worker:Some(rx),total:files.len(),..Self::default()};
        std::thread::spawn(move||{
            for path in files{
                let result=depot.import_chart(&path).map_err(|error|{
                    format!("{}  {error}",path.file_name().unwrap_or_default().to_string_lossy())
                });
                if tx.send(result).is_err(){break;}
            }
        });
    }
    fn poll(&mut self,db:&mut Data)->bool{
        let Some(worker)=&self.worker else{return false;};
        loop{
            match worker.try_recv(){
                Ok(Ok(song))=>{
                    let before=db.songs.len();
                    self.last=Some(db.add_custom(song));
                    self.added+=db.songs.len()-before;
                    self.done+=1;
                }
                Ok(Err(error))=>{self.errors.push(error);self.done+=1;}
                Err(TryRecvError::Empty)=>return false,
                Err(TryRecvError::Disconnected)=>{
                    if self.done!=self.total{self.errors.push("读取谱面中断，请重试".into());}
                    self.worker=None;
                    return true;
                }
            }
        }
    }
}

impl App{
    pub(super) fn pick_charts(&mut self){
        self.sound("Tap1");
        if crate::mobile::available(){
            match self.imports.picker.open("导入自定义谱面",EXTENSIONS,mobile_charts,
                "请将 PEZ、ZIP 或谱面和配套音频放入应用目录的 Charts 文件夹。"){
                Ok(Some(file))=>self.imports.start(Depot::custom(),vec![file]),
                Err(e)=>self.notice(e),
                _=>{}
            }
        }else{
            #[cfg(any(target_os="windows",target_os="macos",target_os="linux"))]
            if let Some(files)=rfd::FileDialog::new().set_title("导入自定义谱面（可多选）")
                .add_filter("谱面文件",EXTENSIONS).pick_files(){
                self.imports.start(Depot::custom(),files);
            }
        }
        cancel_pointer();
    }
    pub(super) fn local_import(&mut self)->bool{
        if self.imports.picker.active(){
            menu_bg("AllSongBlur",0.55,self.grid_time(),0.8);
            if let Some(path)=self.imports.picker.show("导入自定义谱面"){
                self.imports.start(Depot::custom(),vec![path]);
            }
            return true;
        }
        if self.imports.worker.is_none(){
            if self.db.chapters[self.lib.chapter].image!=data::CUSTOM||!matches!(self.scene,Chapters|Songs){return false;}
            let files=macroquad::input::get_dropped_files().into_iter().filter_map(|v|v.path)
                .filter(|path|supported(path)).collect::<Vec<_>>();
            if files.is_empty(){return false;}
            self.imports.start(Depot::custom(),files);
        }
        if self.imports.poll(&mut self.db){
            let result=std::mem::take(&mut self.imports);
            self.lib.refresh_stats(&self.db,&self.cfg);
            if let Some(id)=result.last{
                self.select_custom(id);
            }
            if let Some(error)=result.errors.first(){
                let short=error.chars().take(48).collect::<String>();
                self.notice(format!("新增 {} 首，{} 项失败  {short}",result.added,result.errors.len()));
            }else if result.added==0{
                self.notice("此谱面已导入，已定位到原曲。");
            }else{
                self.notice(format!("已导入 {} 首自定义谱面",result.added));
            }
            cancel_pointer();
            return false;
        }
        menu_bg("AllSongBlur",0.65,self.grid_time(),0.6);
        let progress=&self.imports;
        let panel=Plate::new(415.,350.,770.,200.);
        panel.fill(a(BLACK,0.66));
        center("正在导入自定义谱面",810.,413.,34.,WHITE);
        let bar=panel.row(470.,5.).col(100.,570.);
        bar.fill(a(WHITE,0.26));
        let fraction=progress.done as f32/progress.total.max(1) as f32;
        bar.col(0.,bar.w*fraction).fill(CYAN_LIGHT);
        center(&format!("{} / {}",progress.done,progress.total),790.,509.,22.,WHITE);
        true
    }
}
