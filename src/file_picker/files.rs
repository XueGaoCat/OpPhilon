use super::super::custom;
use crate::mobile::inbox;
use std::{collections::BTreeSet,fs,path::{Path,PathBuf},sync::mpsc::{self,Receiver,TryRecvError}};

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub(crate) enum Kind { Charts, Skins, Fonts, Packs }

impl Kind {
    pub(super) fn folder(self)->&'static str{
        match self{Self::Charts=>inbox::CHARTS,Self::Skins=>inbox::SKINS,Self::Fonts=>"Fonts",Self::Packs=>"Packs"}
    }
    pub(super) fn title(self)->&'static str{
        match self{Self::Charts=>"导入谱面",Self::Skins=>"导入材质包",Self::Fonts=>"导入字体",Self::Packs=>"导入资源包"}
    }
    pub(super) fn extensions(self)->&'static [&'static str]{
        match self{
            Self::Charts=>custom::EXTENSIONS,
            Self::Skins=>crate::skin::PACK_EXTENSIONS,
            Self::Fonts=>&["ttf","otf","ttc","otc","zip"],
            Self::Packs=>crate::assets_pack::PACK_EXTENSIONS,
        }
    }
    pub(super) fn multiple(self)->bool{matches!(self,Self::Charts|Self::Packs)}
    pub(super) fn accepts(self,path:&Path)->bool{
        if self==Self::Charts{return custom::supported(path);}
        path.extension().and_then(|s|s.to_str())
            .is_some_and(|ext|self.extensions().iter().any(|x|x.eq_ignore_ascii_case(ext)))
    }
    #[cfg(any(target_os="android",target_os="ios"))]
    pub(super) fn native_extensions(self)->Vec<&'static str>{
        let mut types=self.extensions().to_vec();
        // The system only grants access to the individual files selected.
        if self==Self::Charts{
            types.extend(["mp3","ogg","wav","m4a","mp4","flac","aac","png","jpg","jpeg","webp",
                "yml","yaml","txt","glsl","frag","fs"]);
        }
        types
    }
}

#[derive(Clone)]
pub(super) struct Places{
    pub root:PathBuf,
    pub shortcuts:Vec<(String,PathBuf)>,
    kind:Kind,
    mobile:bool,
}

impl Places{
    pub fn new(root:PathBuf,kind:Kind,mobile:bool)->Self{
        let inbox=root.join(kind.folder());
        let mut shortcuts=vec![];
        if mobile||inbox.is_dir(){shortcuts.push((kind.folder().into(),inbox));}
        if mobile{
            if kind==Kind::Packs{
                shortcuts.push(("OpPhilon".into(),root.clone()));
                if root.join("AssetsPacks").is_dir(){shortcuts.push(("AssetsPacks".into(),root.join("AssetsPacks")));}
            }
        }else{
            if let Some(home)=std::env::var_os("USERPROFILE").or_else(||std::env::var_os("HOME")){
                let home=PathBuf::from(home);
                for (label,dir) in [("下载","Downloads"),("桌面","Desktop"),("文档","Documents")]{
                    if home.join(dir).is_dir(){shortcuts.push((label.into(),home.join(dir)));}
                }
                shortcuts.push(("个人文件夹".into(),home));
            }
            shortcuts.push(("应用目录".into(),root.clone()));
            #[cfg(windows)]
            {
                // SAFETY: this Win32 query takes no pointers. Do not probe
                // removable or network drives until the user opens one.
                let drives=unsafe{windows::Win32::Storage::FileSystem::GetLogicalDrives()};
                for i in 0..26{
                    if drives&(1<<i)!=0{
                        let name=format!("{}:\\",(b'A'+i) as char);
                        shortcuts.push((format!("磁盘    {name}"),name.into()));
                    }
                }
            }
        }
        Self{root,shortcuts,kind,mobile}
    }

    pub fn allowed(&self,path:&Path)->bool{
        if !self.mobile{return true;}
        if path.components().any(|c|matches!(c,std::path::Component::ParentDir)){return false;}
        if self.kind==Kind::Packs&&path==self.root{return true;}
        path.starts_with(self.root.join(self.kind.folder()))||
            self.kind==Kind::Packs&&path.starts_with(self.root.join("AssetsPacks"))
    }

    fn scan(&self,path:&Path)->Result<Vec<Entry>,String>{
        if !self.allowed(path){return Err("请选择对应的导入目录".into());}
        if self.mobile{
            let root=fs::canonicalize(&self.root).map_err(|e|e.to_string())?;
            let resolved=fs::canonicalize(path).map_err(|e|e.to_string())?;
            if resolved!=root.join(path.strip_prefix(&self.root).map_err(|_|"导入目录无效")?){
                return Err("不支持跳转到其他目录的链接".into());
            }
        }
        let mut rows=vec![];
        let reader=fs::read_dir(path).map_err(|e|format!("无法读取文件夹  {e}"))?;
        for item in reader.flatten(){
            let name=item.file_name().to_string_lossy().into_owned();
            if name.starts_with('.')||name=="System Volume Information"||name=="$RECYCLE.BIN"{continue;}
            let Ok(ty)=item.file_type()else{continue;};
            let file=item.path();
            let folder=ty.is_dir();
            if folder{
                if !self.allowed(&file){continue;}
            }else if !ty.is_file()||!self.kind.accepts(&file){continue;}
            let bytes=if folder{0}else{item.metadata().map_or(0,|v|v.len())};
            let key=name.to_lowercase();
            rows.push(Entry{path:file,name,key,folder,bytes});
        }
        Ok(rows)
    }
}

#[derive(Debug)]
pub(super) struct Entry{
    pub path:PathBuf,
    pub name:String,
    key:String,
    pub folder:bool,
    pub bytes:u64,
}

#[derive(Clone,Copy,PartialEq,Eq,Default)]
pub(super) enum Order{#[default]Name,Size}

type ReadResult=Result<Vec<Entry>,String>;

pub(super) struct Browser{
    pub kind:Kind,
    pub places:Places,
    pub dir:PathBuf,
    entries:Vec<Entry>,
    pub visible:Vec<usize>,
    pub order:Order,
    pub reverse:bool,
    pub chosen:BTreeSet<PathBuf>,
    pub error:String,
    pending:Option<Receiver<ReadResult>>,
}

impl Browser{
    pub fn new(kind:Kind,places:Places)->Self{
        Self{kind,places,dir:PathBuf::new(),entries:vec![],visible:vec![],order:Order::Name,
            reverse:false,chosen:BTreeSet::new(),error:String::new(),pending:None}
    }
    pub fn parent(&self)->Option<PathBuf>{
        self.dir.parent().filter(|p|self.places.allowed(p)).map(Path::to_owned)
    }
    pub fn visit(&mut self,path:PathBuf){
        if !self.places.allowed(&path){return;}
        self.error.clear();
        self.dir=path.clone();
        self.entries.clear();
        self.visible.clear();
        let places=self.places.clone();
        // Replacing the receiver discards stale results when a user navigates
        // away during a slow read from a removable drive.
        let (tx,rx)=mpsc::channel();
        self.pending=Some(rx);
        std::thread::spawn(move||{let _=tx.send(places.scan(&path));});
    }
    pub fn busy(&self)->bool{self.pending.is_some()}
    pub fn poll(&mut self,query:&str)->bool{
        let Some(rx)=self.pending.as_ref() else{return false;};
        let result=match rx.try_recv(){
            Ok(value)=>value,
            Err(TryRecvError::Empty)=>return false,
            Err(TryRecvError::Disconnected)=>Err("目录读取中断，请重试".into())
        };
        self.pending=None;
        match result{
            Ok(entries)=>{
                self.entries=entries;
                self.sort(query);
                true
            },
            Err(e)=>{self.error=e;false}
        }
    }
    pub fn reorder(&mut self,order:Order,query:&str){
        self.reverse=if self.order==order{!self.reverse}else{order==Order::Size};
        self.order=order;
        self.sort(query);
    }
    fn sort(&mut self,query:&str){
        self.entries.sort_unstable_by(|a,b|{
            b.folder.cmp(&a.folder).then_with(||{
                let name=a.key.cmp(&b.key).then_with(||a.name.cmp(&b.name));
                let cmp=if self.order==Order::Size{a.bytes.cmp(&b.bytes).then(name)}else{name};
                if self.reverse{cmp.reverse()}else{cmp}
            })
        });
        self.filter(query);
    }
    pub fn filter(&mut self,query:&str){
        let key=query.to_lowercase();
        let words:Vec<_>=key.split_whitespace().collect();
        self.visible=self.entries.iter().enumerate()
            .filter_map(|(i,e)|words.iter().all(|q|e.key.contains(q)).then_some(i)).collect();
    }
    pub fn at(&self,row:usize)->Option<&Entry>{self.entries.get(*self.visible.get(row)?)}
    pub fn choose(&mut self,file:PathBuf){
        self.error.clear();
        if self.chosen.remove(&file){return;}
        if !self.kind.multiple(){self.chosen.clear();}
        self.chosen.insert(file);
    }
    pub fn select_visible(&mut self,clear:bool){
        if !self.kind.multiple(){return;}
        for &i in &self.visible{
            let item=&self.entries[i];
            if item.folder{continue;}
            if clear{self.chosen.remove(&item.path);}else{self.chosen.insert(item.path.clone());}
        }
    }
    pub fn selection_count(&self)->(usize,usize){
        let (mut selected,mut total)=(0,0);
        for &i in &self.visible{
            let item=&self.entries[i];
            if !item.folder{
                total+=1;
                selected+=self.chosen.contains(&item.path) as usize;
            }
        }
        (selected,total)
    }
}

#[cfg(test)]
mod tests{
    use super::*;

    #[test]
    fn separate_mobile_folders_keep_root_and_installed_files_out(){
        let root=std::env::temp_dir().join(format!("opphilon-inbox-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        inbox::prepare(&root);
        fs::create_dir(root.join("Charts/other")).unwrap();
        fs::create_dir(root.join("save")).unwrap();
        for name in ["SkinPack.zip","Base-4.1.0.zip","chart.pez","Skins/A.zip","Skins/B.phira","Skins/._A.zip",
            "Charts/B.zip","Charts/A.PEZ","Charts/info.json","Charts/extra.json","Charts/song.blockAreaList.json",
            "Charts/other/一首歌.json","Charts/other/audio.ogg","Fonts/C.zip","Packs/Single-4.1.0.zip","save/user.zip"]{
            fs::write(root.join(name),[]).unwrap();
        }
        inbox::prepare(&root);
        let read=|kind:Kind|{
            let places=Places::new(root.clone(),kind,true);
            let mut browser=Browser::new(kind,places);
            browser.dir=root.join(kind.folder());
            browser.entries=browser.places.scan(&browser.dir).unwrap();
            browser.sort("");
            browser
        };
        let skins=read(Kind::Skins);
        assert_eq!(skins.at(0).unwrap().name,"A.zip");
        assert_eq!(skins.at(1).unwrap().name,"B.phira");
        assert_eq!(skins.selection_count(),(0,2));
        assert!(skins.parent().is_none());
        assert!(skins.places.scan(&root.join("Charts")).is_err());
        let mut charts=read(Kind::Charts);
        assert_eq!(charts.visible.len(),3);
        assert!(charts.at(0).unwrap().folder);
        assert_eq!(charts.at(1).unwrap().name,"A.PEZ");
        assert!(charts.places.scan(&root.join("Charts/../save")).is_err());
        assert!(charts.places.scan(&root).is_err());
        charts.filter("pEz  A");
        charts.select_visible(false);
        assert_eq!(charts.selection_count(),(1,1));
        charts.reorder(Order::Size,"");
        assert_eq!(charts.selection_count(),(1,2));
        charts.filter("zip");
        charts.select_visible(false);
        assert_eq!(charts.chosen.len(),2);
        charts.select_visible(true);
        assert_eq!(charts.chosen.first().unwrap(),&root.join("Charts/A.PEZ"));
        assert_eq!(charts.places.scan(&root.join("Charts/other")).unwrap()[0].name,"一首歌.json");
        let packs=read(Kind::Packs);
        assert_eq!(packs.parent(),Some(root.clone()));
        assert!(packs.places.allowed(&root.join("AssetsPacks")));
        assert!(!packs.places.allowed(&root.join("save")));
        assert!(packs.places.scan(&root).unwrap().iter().all(|entry|!entry.folder||entry.path.ends_with("Packs")));
        assert_eq!(read(Kind::Fonts).selection_count(),(0,1));
        fs::remove_dir_all(root).unwrap();
    }
}
