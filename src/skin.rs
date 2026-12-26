//! Local Phira packages: validate known members, never extract archive paths.
use macroquad::prelude::*;
use serde::Deserialize;
use std::{cell::RefCell,collections::BTreeMap,fs,io::{Cursor,Read},path::{Path,PathBuf},sync::Arc,time::{SystemTime,UNIX_EPOCH}};
use zip::ZipArchive;
pub(crate) mod blend;
const ROOT:&str="save/skins";
const TEX:[&str;9]=["click.png","drag.png","flick.png","hold.png","click_mh.png","drag_mh.png","flick_mh.png","hold_mh.png","hit_fx.png"];
const AUDIO:[&str;4]=["click","drag","flick","ending"];
const EXT:[&str;3]=["ogg","wav","mp3"];
const MAX:u64=128<<20;
#[derive(Clone,Debug,Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Info{
    pub name:String,
    #[serde(default)] pub author:String,
    #[serde(default)] pub description:String,
    pub hit_fx:(u32,u32),
    #[serde(default="duration")] pub hit_fx_duration:f32,
    #[serde(default="one")] pub hit_fx_scale:f32,
    #[serde(default)] pub hit_fx_rotate:bool,
    #[serde(default="yes")] pub hit_fx_tinted:bool,
    #[serde(default)] pub hide_particles:bool,
    pub hold_atlas:(u32,u32),
    #[serde(rename="holdAtlasMH")] pub hold_atlas_mh:(u32,u32),
    #[serde(default)] pub hold_repeat:bool,
    #[serde(default)] pub hold_keep_head:bool,
    #[serde(default)] pub hold_compact:bool,
    #[serde(default="perfect")] pub color_perfect:u32,
    #[serde(default="good")] pub color_good:u32,
}
fn duration()->f32{0.5} fn one()->f32{1.} fn yes()->bool{true}
fn perfect()->u32{0xe1ffec9f} fn good()->u32{0xebb4e1ff}
fn err(e:impl std::fmt::Display)->String{e.to_string()}
fn limit(name:&str)->Option<u64>{
    match name{
        "info.yml"=>Some(32<<10),
        n if TEX.contains(&n)=>Some(24<<20),
        n if n.rsplit_once('.').is_some_and(|(s,e)|AUDIO.contains(&s)&&EXT.contains(&e))=>Some(20<<20),
        _=>None,
    }
}
fn read(file:impl Read,max:u64)->Result<Vec<u8>,String>{
    let mut b=Vec::new();file.take(max+1).read_to_end(&mut b).map_err(err)?;
    if b.len() as u64>max{return Err("材质包文件超过大小限制".into());} Ok(b)
}
fn meta(b:&[u8])->Result<Info,String>{
    let i:Info=serde_yaml::from_slice(b.strip_prefix(&[0xef,0xbb,0xbf]).unwrap_or(b)).map_err(|e|format!("info.yml：{e}"))?;
    if i.name.trim().is_empty()||i.name.len()>100||i.author.len()>256||i.description.len()>1000{return Err("名称、作者或简介不合法".into());}
    if !(1..=10240).contains(&i.hit_fx.0.saturating_mul(i.hit_fx.1))||!(0.01..=5.).contains(&i.hit_fx_duration)||!(0.01..=8.).contains(&i.hit_fx_scale){return Err("打击特效帧数、时长或缩放无效".into());}
    Ok(i)
}
struct Pack{info:Info,images:Vec<image::RgbaImage>,sounds:[Option<Arc<[u8]>>;4]}
impl Pack{
    fn load(mut get:impl FnMut(&str)->Result<Option<Vec<u8>>,String>)->Result<Self,String>{
        let info=meta(&get("info.yml")?.ok_or("缺少 info.yml")?)?;
        let mut images=Vec::new();let mut pixels=0u64;
        for n in TEX{
            let b=get(n)?.ok_or_else(||format!("缺少 {n}"))?;
            let img=||image::ImageReader::with_format(Cursor::new(&b),image::ImageFormat::Png);
            let (w,h)=img().into_dimensions().map_err(|e|format!("{n}：{e}"))?;
            pixels+=u64::from(w)*u64::from(h);
            if w==0||h==0||w>4096||h>4096||pixels>36_000_000{return Err(format!("贴图尺寸过大：{n}"));}
            images.push(img().decode().map_err(err)?.into_rgba8());
        }
        for (i,(t,h)) in [(3,info.hold_atlas),(7,info.hold_atlas_mh)]{
            if t.saturating_add(h)>=images[i].height(){return Err(format!("长条切片无效：{}",TEX[i]));}
        }
        if images[8].width()%info.hit_fx.0!=0||images[8].height()%info.hit_fx.1!=0{return Err("hit_fx.png 与帧矩阵不匹配".into());}
        let mut sounds=std::array::from_fn(|_|None);
        for (i,n) in AUDIO.iter().enumerate(){for ext in EXT{
            let name=format!("{n}.{ext}");
            if let Some(b)=get(&name)?{
                let bytes:Arc<[u8]>=b.into();
                let mut dec=rodio::Decoder::new(Cursor::new(bytes.clone())).map_err(|e|format!("{name}：{e}"))?;
                if dec.next().is_none(){return Err(format!("{name} 没有有效音频"));}
                sounds[i]=Some(bytes);break;
            }
        }}
        Ok(Self{info,images,sounds})
    }
}
fn zip_files(path:&Path)->Result<BTreeMap<String,Vec<u8>>,String>{
    let f=fs::File::open(path).map_err(err)?;
    if f.metadata().map_err(err)?.len()>MAX{return Err("材质包超过 128 MiB".into());}
    let mut z=ZipArchive::new(f).map_err(|e|format!("无法打开材质包 ZIP：{e}"))?;
    if z.len()>512{return Err("材质包文件过多".into());}
    let mut selected=BTreeMap::new();let mut root=None;
    for i in 0..z.len(){
        let item=z.by_index_raw(i).map_err(err)?;
        if item.is_dir(){continue;}
        let path=item.name().replace('\\',"/");
        if path.split('/').any(|p|p.is_empty()||p=="."||p==".."||p.contains(':')){return Err("材质包包含不安全的路径".into());}
        if path.starts_with("__MACOSX/"){continue;}
        let (dir,n)=path.rsplit_once('/').unwrap_or(("",&path));
        let mut n=n.to_ascii_lowercase();if n=="info.yaml"{n="info.yml".into();}
        let Some(max)=limit(&n) else{continue;};
        if item.unix_mode().is_some_and(|m|m&0o170000==0o120000){return Err("材质包不允许符号链接".into());}
        if n=="info.yml"&&root.replace(dir.to_owned()).is_some(){return Err("材质包有多个 info.yml".into());}
        if selected.insert((dir.to_owned(),n),(i,max)).is_some(){return Err("材质包包含重名文件".into());}
    }
    let root=root.ok_or("缺少 info.yml，这不是 Phira 材质包")?;
    let mut files=BTreeMap::new();let mut total=0u64;
    for ((dir,n),(i,max)) in selected{if dir==root{
        let item=z.by_index(i).map_err(err)?;
        if item.size()>max||total.saturating_add(item.size())>MAX{return Err("材质包解压大小超限".into());}
        let b=read(item,max.min(MAX-total))?;total+=b.len() as u64;files.insert(n,b);
    }}
    Ok(files)
}
pub fn install(path:&Path)->Result<String,String>{install_at(path,Path::new(ROOT))}
fn install_at(path:&Path,root:&Path)->Result<String,String>{
    let files=zip_files(path)?;
    Pack::load(|n|Ok(files.get(n).cloned()))?;
    let id=format!("{:x}-{:x}",std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).map_err(err)?.as_nanos());
    fs::create_dir_all(root).map_err(err)?;
    let temp=root.join(format!(".{id}.partial"));fs::create_dir(&temp).map_err(err)?;
    let result=(||{for(n,b)in files{fs::write(temp.join(n),b)?;}fs::rename(&temp,root.join(&id))})();
    if result.is_err(){let _=fs::remove_dir_all(&temp);}
    result.map(|()|id).map_err(err)
}
fn directory(id:&str)->Result<PathBuf,String>{
    if id.is_empty()||id.len()>48||!id.bytes().all(|c|c.is_ascii_hexdigit()||c==b'-'){return Err("材质包编号无效".into());}
    let p=Path::new(ROOT).join(id);
    if !fs::symlink_metadata(&p).map_err(err)?.file_type().is_dir(){return Err("材质包目录无效".into());}Ok(p)
}
fn local(dir:&Path,n:&str)->Result<Option<Vec<u8>>,String>{
    match fs::File::open(dir.join(n)){
        Ok(f)=>read(f,limit(n).unwrap()).map(Some),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(None),Err(e)=>Err(err(e)),
    }
}
pub fn remove(id:&str)->Result<(),String>{fs::remove_dir_all(directory(id)?).map_err(err)}
fn mobile_skin_file(path:&Path)->bool{
    path.is_file()&&path.extension().and_then(|e|e.to_str()).is_some_and(|e|{
        matches!(e.to_ascii_lowercase().as_str(),"zip"|"respack"|"phira")
    })
}
/// Mobile builds use the same app-folder convention as AssetsPack: place the
/// file in the writable data directory (or the iOS Documents folder) and tap
/// Import. Exact `SkinPack.*` names win over versioned duplicates.
pub fn mobile_skin_pack()->Result<Option<PathBuf>,String>{
    let roots=vec![std::env::current_dir().map_err(err)?];
    #[cfg(target_os="ios")]
    let roots={
        let mut roots=roots;
        if let Some(parent)=roots[0].parent()&&parent.ends_with("Documents"){roots.push(parent.to_path_buf());}
        roots
    };
    let mut exact=Vec::new();
    let mut versioned=Vec::new();
    for root in roots{
        let Ok(entries)=fs::read_dir(&root) else{continue;};
        for entry in entries.flatten(){
            let path=entry.path();
            if !mobile_skin_file(&path){continue;}
            let name=path.file_stem().and_then(|s|s.to_str()).unwrap_or("");
            if name.eq_ignore_ascii_case("SkinPack"){exact.push(path);}
            else if name.starts_with("OpPhilon-Skin-")||name.starts_with("SkinPack-"){
                versioned.push(path);
            }
        }
    }
    exact.sort();
    versioned.sort();
    if let Some(path)=exact.into_iter().next(){return Ok(Some(path));}
    if versioned.len()>1{return Err("发现多个材质包，请将需要的文件重命名为 SkinPack.zip".into());}
    Ok(versioned.into_iter().next())
}
pub fn installed()->Vec<(String,Info)>{
    let mut out=Vec::new();
    if let Ok(entries)=fs::read_dir(ROOT){for e in entries.flatten(){
        let id=e.file_name().to_string_lossy().into_owned();
        if let Ok(dir)=directory(&id)&&let Ok(Some(b))=local(&dir,"info.yml")&&let Ok(info)=meta(&b){out.push((id,info));}
    }}
    out.sort_by(|a,b|a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()).then(a.0.cmp(&b.0)));out
}
pub struct Skin{
    pub info:Info,pub notes:[[Texture2D;3];2],pub holds:[[Option<Texture2D>;3];2],pub hit:Texture2D,
    sounds:[Option<Arc<[u8]>>;4],
}
fn tex(img:&image::RgbaImage)->Texture2D{
    let t=Texture2D::from_rgba8(img.width() as u16,img.height() as u16,img.as_raw());t.set_filter(FilterMode::Linear);t
}
impl Skin{
    pub fn load(id:&str)->Result<Self,String>{
        let dir=directory(id)?;let mut p=Pack::load(|n|local(&dir,n))?;
        for image in &mut p.images{blend::prepare(image);}
        let notes=std::array::from_fn(|i|std::array::from_fn(|j|tex(&p.images[i*4+j])));
        let holds=std::array::from_fn(|i|{
            let img=&p.images[i*4+3];let (t,h)=if i==0{p.info.hold_atlas}else{p.info.hold_atlas_mh};let b=img.height()-t-h;
            [(0,t),(t,b),(t+b,h)].map(|(y,n)|(n>0).then(||tex(&image::imageops::crop_imm(img,0,y,img.width(),n).to_image())))
        });
        Ok(Self{info:p.info,notes,holds,hit:tex(&p.images[8]),sounds:p.sounds})
    }
    pub fn fx_color(&self,perfect:bool)->Color{
        let v=if perfect{self.info.color_perfect}else{self.info.color_good};
        color_u8!((v>>16) as u8,(v>>8) as u8,v as u8,if v>0xffffff{(v>>24) as u8}else{255})
    }
    pub fn draw_hit(&self,center:Vec2,width:f32,age:f32,perfect:bool,angle:f32,seed:u32){
        let info=&self.info;
        if !(0.0..info.hit_fx_duration).contains(&age){return;}
        let t=age/info.hit_fx_duration;
        let (cols,rows)=info.hit_fx;
        let index=((cols*rows) as f32*t) as u32;
        let index=index.min(cols*rows-1);
        let cell=vec2(self.hit.width()/cols as f32,self.hit.height()/rows as f32);
        let size=vec2(1.,cell.y/cell.x)*width*1.6*info.hit_fx_scale;
        let color=self.fx_color(perfect);
        let origin=center-size*0.5;
        draw_texture_ex(&self.hit,origin.x,origin.y,if info.hit_fx_tinted{color}else{WHITE},DrawTextureParams{
            source:Some(Rect::new((index%cols) as f32*cell.x,(index/cols) as f32*cell.y,cell.x,cell.y)),
            dest_size:Some(size),rotation:if info.hit_fx_rotate{angle}else{0.},..Default::default()
        });
        if !info.hide_particles{
            for i in 0..4{
                let dir=std::f32::consts::TAU*((seed%101) as f32/101.+i as f32/4.);
                let p=center+Vec2::from_angle(dir)*size.x*0.72*(1.-(1.-t).powi(3));
                let side=size.x*0.067*(1.-t);
                draw_rectangle(p.x-side/2.,p.y-side/2.,side,side,color.with_alpha(color.a*(1.-t)));
            }
        }
    }
    pub fn sound(&self,i:usize)->Option<Arc<[u8]>>{self.sounds.get(i)?.clone()}
}
thread_local!{static ACTIVE:RefCell<Option<Skin>>=const{RefCell::new(None)};}
pub fn activate(id:Option<&str>)->Result<(),String>{let value=id.map(Skin::load).transpose()?;ACTIVE.with_borrow_mut(|s|*s=value);Ok(())}
pub fn with_active<T>(f:impl FnOnce(Option<&Skin>)->T)->T{ACTIVE.with_borrow(|s|f(s.as_ref()))}

#[cfg(test)]
mod tests{
    use super::*;
    use zip::{ZipWriter,write::SimpleFileOptions};
    use std::io::Write;
    const INFO:&[u8]=b"name: Test\nauthor: Demo\nhitFx: [2, 2]\nholdAtlas: [1, 2]\nholdAtlasMH: [2, 1]\n";
    #[test] fn wrapped_pack_import_and_traversal_rejection(){
        let root=std::env::temp_dir().join(format!("opphilon-skin-{}",std::process::id()));fs::create_dir_all(&root).unwrap();
        let path=root.join("skin.zip");
        let mut b=Cursor::new(Vec::new());image::RgbaImage::new(4,4).write_to(&mut b,image::ImageFormat::Png).unwrap();
        for bad in [false,true]{
            let mut z=ZipWriter::new(fs::File::create(&path).unwrap());let p=if bad{"../wrap"}else{"wrap"};
            z.start_file(format!("{p}/info.yml"),SimpleFileOptions::default()).unwrap();z.write_all(INFO).unwrap();
            for n in TEX{z.start_file(format!("{p}/{n}"),SimpleFileOptions::default()).unwrap();z.write_all(b.get_ref()).unwrap();}z.finish().unwrap();
            let r=install_at(&path,&root.join("packs"));assert_eq!(r.is_err(),bad,"{r:?}");
        }
        assert!(meta(b"name: Bad\nhitFx: [0, 4]\nholdAtlas: [0,0]\nholdAtlasMH: [0,0]").is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
