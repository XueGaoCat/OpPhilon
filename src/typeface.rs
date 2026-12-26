//! Font families and the local font library. Only the bytes of a selected
//! outline font are ever copied from a ZIP, never its paths or other files.
use ab_glyph::{Font, FontArc, FontRef, FontVec, VariableFont};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub const NOTO: &str = "noto";
pub const CLASSIC: &str = "classic";
pub const NOTO_BYTES: &[u8] = include_bytes!("../public/NotoSansSC-VF.ttf");
const LIBRARY: &str = "save/fonts";
const MAX_FONT: u64 = 64 * 1024 * 1024;
const EXTENSIONS: [&str; 4] = ["ttf", "otf", "ttc", "otc"];
const WEIGHTS: [f32; 3] = [400., 500., 600.];

#[derive(Clone)]
pub struct Family {
    /// Regular, medium and semibold; all three share one buffer for a single
    /// static face. Noto remains available even for a Latin-only import.
    pub fonts: Vec<FontArc>,
    pub primary: usize,
}

impl Family {
    pub fn noto() -> Self {
        let fonts = WEIGHTS.into_iter().map(|weight| {
            let mut font = FontRef::try_from_slice(NOTO_BYTES).expect("bundled Noto Sans SC");
            font.set_variation(b"wght", weight);
            FontArc::new(font)
        }).collect();
        Self { fonts, primary: 0 }
    }

    pub fn load(id: &str) -> Result<Self, String> {
        let mut family = Self::noto();
        match id {
            NOTO => return Ok(family),
            CLASSIC => {
                for name in ["regular", "medium", "bold"] {
                    let bytes = read_font(&Path::new("assets/font").join(format!("{name}.ttf")))?;
                    family.fonts.push(open_face(bytes)?);
                }
            }
            _ => {
                let bytes = read_font(&managed(Path::new(LIBRARY), id)?)?;
                let face = open_face(bytes)?;
                family.fonts.extend([face.clone(),face.clone(),face]);
            }
        }
        family.primary = 3;
        Ok(family)
    }

    pub fn resolve(&self, role: usize, ch: char) -> usize {
        let primary = self.primary + role;
        if self.fonts[primary].glyph_id(ch).0 != 0 { return primary; }
        if role != 0 && self.fonts[self.primary].glyph_id(ch).0 != 0 { return self.primary; }
        role
    }
}

fn open_face(bytes: Vec<u8>) -> Result<FontArc,String> {
    let mut font = FontVec::try_from_vec(bytes).map_err(|_|"字体文件损坏或格式不受支持")?;
    validate(&font)?;
    font.set_variation(b"wght", 400.);
    Ok(FontArc::new(font))
}

fn validate(font: &impl Font) -> Result<(),String> {
    if font.units_per_em().unwrap_or(0.) < 1. || font.height_unscaled() <= 0.
        || !font.codepoint_ids().take(512).any(|(id,_)| id.0 != 0 && font.outline(id).is_some()) {
        Err("没有可显示的矢量字形".into())
    } else {
        Ok(())
    }
}

fn extension(path: &Path) -> String {
    path.extension().and_then(|v|v.to_str()).unwrap_or("").to_ascii_lowercase()
}

fn read_limited(src: impl Read, size: u64) -> Result<Vec<u8>, String> {
    if size == 0 || size > MAX_FONT { return Err("字体文件为空或超过 64 MiB".into()); }
    let mut buf = Vec::with_capacity(size.min(1024 * 1024) as usize);
    src.take(MAX_FONT+1).read_to_end(&mut buf).map_err(|e|e.to_string())?;
    if buf.len() as u64 != size { return Err("字体文件长度不匹配".into()); }
    Ok(buf)
}

fn read_font(path: &Path) -> Result<Vec<u8>,String> {
    let file = File::open(path).map_err(|_| "找不到字体文件，请重新导入")?;
    let metadata = file.metadata().map_err(|e|e.to_string())?;
    if !metadata.is_file() { return Err("请选择字体文件".into()); }
    read_limited(file, metadata.len())
}

fn managed(base: &Path, id: &str) -> Result<PathBuf, String> {
    let path = Path::new(id);
    if !id.starts_with("user-") || id.contains(['/', '\\', ':', '\0'])
        || !EXTENSIONS.contains(&extension(path).as_str()) {
        return Err("无效的字体名称".into());
    }
    let file = base.join(path);
    if file.is_symlink() { return Err("无法读取字体链接".into()); }
    Ok(file)
}

pub fn installed() -> Vec<String> {
    let base = Path::new(LIBRARY);
    let mut users: Vec<_> = fs::read_dir(base).into_iter().flatten().flatten()
        .filter_map(|item| item.file_name().into_string().ok())
        .filter(|id| managed(base,id).is_ok_and(|p|p.is_file())).collect();
    users.sort_unstable();
    let mut ids = vec![NOTO.into(), CLASSIC.into()];
    ids.extend(users);
    ids
}

pub fn label(id: &str) -> &str {
    match id {
        NOTO => "Noto Sans SC",
        CLASSIC => "思源黑体 / Saira",
        _ => Path::new(id.trim_start_matches("user-")).file_stem()
            .and_then(|s|s.to_str()).unwrap_or("自定义字体"),
    }
}

pub fn remove(id: &str) -> Result<(),String> {
    fs::remove_file(managed(Path::new(LIBRARY),id)?).map_err(|e|e.to_string())
}

fn zip_face(path: &Path) -> Result<(PathBuf,Vec<u8>), String> {
    let file = File::open(path).map_err(|e|e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| "无法读取 ZIP 文件")?;
    let mut candidates = Vec::new();
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i).map_err(|e|e.to_string())?;
        let Some(file) = entry.enclosed_name() else { continue; };
        let stem=file.file_stem().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
        if !entry.is_file() || stem.starts_with('.') || entry.size() > MAX_FONT
            || !EXTENSIONS.contains(&extension(&file).as_str()) { continue; }
        let priority = if stem.contains("regular") {0}
            else if stem.contains("variable") || stem.contains("wght") {1}
            else if stem.contains("medium") {2} else {3};
        candidates.push((priority,file,i));
    }
    let (_,file,i) = candidates.into_iter().min().ok_or("ZIP 中没有支持的字体")?;
    let entry = archive.by_index(i).map_err(|e|e.to_string())?;
    let size=entry.size();
    Ok((file, read_limited(entry,size)?))
}

pub fn install(path: &Path) -> Result<String,String> {
    install_into(path,Path::new(LIBRARY))
}

fn install_into(path: &Path, base: &Path) -> Result<String,String> {
    let (source, bytes) = match extension(path).as_str() {
        "zip" => zip_face(path)?,
        ext if EXTENSIONS.contains(&ext) => (path.to_owned(),read_font(path)?),
        _ => return Err("请选择 TTF、OTF、TTC、OTC 或 ZIP 字体文件".into()),
    };
    let face=FontRef::try_from_slice(&bytes).map_err(|_| "字体文件损坏或格式不受支持")?;
    validate(&face)?;
    let stem: String = source.file_stem().and_then(|s|s.to_str()).unwrap_or("")
        .chars().filter(|ch|ch.is_alphanumeric() || " -_().".contains(*ch)).take(56).collect();
    let stem = if stem.trim().is_empty() {"Font"} else {stem.trim()};
    let ext=extension(&source);
    fs::create_dir_all(base).map_err(|e|e.to_string())?;
    for n in 1..=1000 {
        let suffix=if n==1 {String::new()} else {format!(" ({n})")};
        let id=format!("user-{stem}{suffix}.{ext}");
        let target=managed(base,&id)?;
        match OpenOptions::new().write(true).create_new(true).open(&target) {
            Ok(mut file) => {
                if let Err(e)=file.write_all(&bytes).and_then(|_|file.sync_all()){
                    drop(file);
                    let _=fs::remove_file(&target);
                    return Err(e.to_string());
                }
                return Ok(id);
            }
            Err(e) if e.kind()==io::ErrorKind::AlreadyExists => {
                if read_font(&target).is_ok_and(|stored|stored==bytes) { return Ok(id); }
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("同名字体过多，请重命名后再试".into())
}

// On mobile, let the player choose from files in the app folder. Only
// explicitly named font packs are considered ZIPs in the shared root.
pub fn mobile_files() -> Vec<PathBuf> {
    let Ok(root)=std::env::current_dir() else {return vec![];};
    let mut roots=vec![root.clone()];
    if let Some(parent)=root.parent().filter(|p|p.ends_with("Documents")) {
        roots.push(parent.to_owned());
    }
    let mut files=vec![];
    for root in roots {
        for dir in [root.clone(),root.join("Fonts")] {
            for item in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path=item.path();
                if !item.file_type().is_ok_and(|kind|kind.is_file()) {continue;}
                let ext=extension(&path);
                let name=item.file_name().to_string_lossy().to_ascii_lowercase();
                if EXTENSIONS.contains(&ext.as_str()) || (ext=="zip" &&
                    (dir!=root || name.starts_with("font") || name.starts_with("noto_sans"))) {
                    files.push(path);
                }
            }
        }
    }
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::{ZipWriter, write::SimpleFileOptions};

    #[test]
    fn old_profiles_and_font_roles_have_a_cjk_default(){
        let profile:crate::data::Profile=serde_json::from_str(r#"{"name":"tester"}"#).unwrap();
        assert_eq!(profile.font,NOTO);
        let family=Family::noto();
        for role in 0..3{
            assert_eq!(family.resolve(role,'谱'),role);
            assert_ne!(family.fonts[role].glyph_id('谱').0,0);
        }
        let width=|role:usize|family.fonts[role].h_advance_unscaled(family.fonts[role].glyph_id('A'));
        assert!(width(0)!=width(2));
        if Path::new("assets/font/bold.ttf").is_file(){
            let classic=Family::load(CLASSIC).unwrap();
            assert_eq!(classic.resolve(2,'A'),5);
            assert_ne!(classic.fonts[classic.resolve(2,'谱')].glyph_id('谱').0,0);
        }
    }

    #[test]
    fn imported_zip_selects_regular_and_cannot_write_outside_library(){
        let root=std::env::temp_dir().join(format!("opphilon-fonts-{}",std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let base=root.join("library");
        let zip=root.join("type.zip");
        let mut writer=ZipWriter::new(File::create(&zip).unwrap());
        let options=SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (path,data) in [("../escape.ttf",b"bad".as_slice()),("static/Type-Bold.ttf",b"bad"),("static/Type-Regular.ttf",NOTO_BYTES)]{
            writer.start_file(path,options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
        let id=install_into(&zip,&base).unwrap();
        assert_eq!(id,"user-Type-Regular.ttf");
        assert_eq!(install_into(&zip,&base).unwrap(),id);
        assert_eq!(fs::read_dir(&base).unwrap().count(),1);
        assert!(!root.join("escape.ttf").exists());
        assert!(managed(&base,"user-../escape.ttf").is_err());
        let bad=root.join("invalid.otf");
        fs::write(&bad,b"not a font").unwrap();
        assert!(install_into(&bad,&base).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
