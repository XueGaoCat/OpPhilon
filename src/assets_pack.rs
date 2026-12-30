//! Public builds ship without the copyrighted game assets. This module picks
//! a writable data root, shows the AssetsPack importer when that root has no
//! assets yet, and extracts a self-contained `assets/` tree from a pack.
//!
//! The rest of the game keeps using its existing relative paths: after
//! `prepare()` the process working directory is the data root, so `assets/`,
//! `save/` and the Phira package store all live next to the imported pack.

use crate::ui::Layout;
use crate::app::file_picker::{Kind,Picker};
use crate::app::announcements::{Board, IMPORT_BLUE, import_button};
use macroquad::input::get_dropped_files;
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use zip::ZipArchive;
pub(crate) mod chapters;
#[cfg(any(test, target_os = "android", target_os = "ios"))]
mod mobile;

const PACK_MANIFEST_FILE: &str = "assetspack.json";
const INSTALLED_MANIFEST_FILE: &str = "assets-pack.json";
pub const PACK_EXTENSIONS: &[&str] = &["zip", "pack", "assetspack"];

#[derive(Clone, Debug)]
pub struct Runtime {
    /// Writable data root used for assets, saves and Phira packages.
    pub root: PathBuf,
    /// The importer must run before the normal game can load.
    pub needs_pack: bool,
    /// True when this is not the development working tree.
    pub public: bool,
    pub pending: Vec<PathBuf>,
}

impl Runtime {
    pub fn assets_present(&self) -> bool {
        self.root.join("assets/catalog.json").is_file()
    }
}

fn arg_value(args: &[String], names: &[&str]) -> Option<String> {
    for i in 0..args.len() {
        for name in names {
            if args[i] == *name {
                return args.get(i + 1).cloned();
            }
            if let Some(value) = args[i].strip_prefix(&format!("{name}=")) {
                return Some(value.to_owned());
            }
        }
    }
    None
}

/// Android's writable per-app directory, resolved through JNI.
#[cfg(target_os = "android")]
fn android_files_dir() -> Option<PathBuf> {
    use jni::{jni_sig, jni_str, objects::{JObject, JString}};
    let context = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(context.vm() as *mut _) };
    vm.attach_current_thread(|env| -> jni::errors::Result<String> {
        let activity = unsafe { JObject::from_raw(env, context.context() as _) };
        // Context.getExternalFilesDir(null) -> File (external, user-visible),
        // falling back to the private Context.getFilesDir() on any error.
        let null = JObject::null();
        let external = env
            .call_method(&activity, jni_str!("getExternalFilesDir"), jni_sig!("(Ljava/lang/String;)Ljava/io/File;"), &[jni::objects::JValue::Object(&null)])
            .ok()
            .and_then(|v| v.l().ok())
            .filter(|file| !file.is_null());
        let file = match external {
            Some(file) => file,
            None => env
                .call_method(&activity, jni_str!("getFilesDir"), jni_sig!("()Ljava/io/File;"), &[])?
                .l()?,
        };
        let absolute = env
            .call_method(&file, jni_str!("getAbsolutePath"), jni_sig!("()Ljava/lang/String;"), &[])?
            .l()?;
        let jstring = unsafe { JString::from_raw(env, absolute.as_raw()) };
        Ok(jstring.to_string())
    })
    .ok()
    .map(|path| PathBuf::from(path).join("OpPhilon"))
}

/// iOS Documents directory, resolved through Foundation.
#[cfg(target_os = "ios")]
fn ios_documents_dir() -> Option<PathBuf> {
    use objc2_foundation::{NSFileManager, NSSearchPathDirectory, NSSearchPathDomainMask};
    let manager = NSFileManager::defaultManager();
    let urls = manager.URLsForDirectory_inDomains(
        NSSearchPathDirectory::DocumentDirectory,
        NSSearchPathDomainMask::UserDomainMask,
    );
    let url = urls.firstObject()?;
    let path = url.path()?;
    Some(PathBuf::from(path.to_string()).join("OpPhilon"))
}

fn default_data_root() -> PathBuf {
    if let Some(dir) = env::var_os("OPPHILON_DATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    #[cfg(windows)]
    if let Some(dir) = env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir).join("OpPhilon");
    }
    #[cfg(target_os = "android")]
    if let Some(dir) = android_files_dir() {
        return dir;
    }
    #[cfg(target_os = "ios")]
    if let Some(dir) = ios_documents_dir() {
        return dir;
    }
    #[cfg(not(any(windows, target_os = "android", target_os = "ios")))]
    if let Some(dir) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir).join("op-philon");
    }
    #[cfg(not(any(windows, target_os = "android", target_os = "ios")))]
    if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home).join(".local/share/op-philon");
    }
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("OpPhilonData")))
        .unwrap_or_else(|| PathBuf::from("OpPhilonData"))
}

fn absolute(path: &Path, base: &Path) -> PathBuf {
    if path.is_absolute() { path.to_path_buf() } else { base.join(path) }
}

fn pending_path() -> PathBuf {
    PathBuf::from("save/pending-assets-pack.txt")
}

fn read_pending_path(root: &Path) -> Option<PathBuf> {
    let path = root.join(pending_path());
    let text = fs::read_to_string(&path).ok()?;
    let value = text.trim();
    if value.is_empty() {
        return None;
    }
    let path = PathBuf::from(value);
    let path = if path.is_absolute() { path } else { root.join(path) };
    path.is_file().then_some(path)
}

fn enter_data_root(root:&Path)->Result<(),String>{
    fs::create_dir_all(root).map_err(|e|format!("无法创建数据目录 {}  {e}",root.display()))?;
    #[cfg(any(target_os="android",target_os="ios"))]
    {
        fs::read_dir(root).map_err(|e|format!("无法读取数据目录 {}  {e}",root.display()))?;
        // A directory pre-created over USB or adb may exist but belong to
        // another user. Detect this before the first pack import starts.
        let probe=root.join(format!(".opphilon-write-{}-{}",std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos()));
        let file=fs::File::create_new(&probe)
            .map_err(|e|format!("无法写入数据目录 {}  {e}",root.display()))?;
        drop(file);
        let _=fs::remove_file(probe);
    }
    env::set_current_dir(root).map_err(|e|format!("无法进入数据目录 {}  {e}",root.display()))
}

/// Fallbacks for a locked-down Windows profile where `%LOCALAPPDATA%` cannot
/// be created. The EXE directory keeps a single-file distribution portable;
/// the temp directory is the last resort for a read-only install folder.
fn fallback_data_roots()->Vec<PathBuf>{
    let mut roots=Vec::new();
    if let Ok(exe)=env::current_exe()&&let Some(dir)=exe.parent(){
        roots.push(dir.join("OpPhilonData"));
    }
    if let Ok(cwd)=env::current_dir(){roots.push(cwd.join("OpPhilonData"));}
    roots.push(env::temp_dir().join("OpPhilon"));
    roots
}

/// Resolve the data root and switch the process working directory into it.
/// A developer checkout with `assets/catalog.json` keeps using that checkout.
pub fn prepare() -> Result<Runtime, String> {
    let args = env::args().collect::<Vec<_>>();
    let mut imports=Vec::new();
    for (i, arg) in args.iter().enumerate() {
        if matches!(arg.as_str(),"--import"|"--pack") {
            imports.push(args.get(i+1).ok_or("请在 --import 后指定文件或文件夹")?.clone());
        } else if let Some(path)=arg.strip_prefix("--import=").or_else(||arg.strip_prefix("--pack=")) {
            imports.push(path.into());
        }
    }
    let force_public = cfg!(feature = "public") || args.iter().any(|a| a == "--public") || !imports.is_empty();
    let data_dir = arg_value(&args, &["--data-dir"]);
    let cwd = env::current_dir().map_err(|e| format!("无法读取当前目录  {e}"))?;
    let local_assets = cwd.join("assets/catalog.json").is_file();
    let public = if !force_public && data_dir.is_none() && local_assets {
        false
    } else {
        let preferred=if let Some(dir)=data_dir{absolute(&PathBuf::from(dir),&cwd)}else{default_data_root()};
        let mut candidates=vec![preferred];
        if !crate::mobile::available()&&arg_value(&args,&["--data-dir"]).is_none(){
            candidates.extend(fallback_data_roots());
        }
        let mut last_error=None;
        let mut entered=false;
        for root in candidates{
            match enter_data_root(&root){
                Ok(())=>{entered=true;break;},
                Err(error)=>{last_error=Some(error);},
            }
        }
        if !entered {
            return Err(last_error.unwrap_or_else(||"无法进入数据目录".into()));
        }
        true
    };
    let root = env::current_dir().map_err(|e| format!("无法读取数据目录  {e}"))?;
    #[cfg(any(target_os="android",target_os="ios"))]
    crate::mobile::inbox::prepare(&root);
    let mut pending = Vec::new();
    if imports.is_empty() && public && let Some(path)=read_pending_path(&root) {pending.push(path);}
    for file in imports {
        let file = absolute(&PathBuf::from(file), &cwd);
        if file.is_dir(){
            let files=pack_directory(&file);
            if files.is_empty(){return Err(format!("目录中没有资源包  {}",file.display()));}
            pending.extend(files);
        }else if file.is_file(){
            pending.push(file);
        }else{
            return Err(format!("找不到 AssetsPack: {}", file.display()));
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    if public && pending.is_empty() {
        pending=mobile::discover(&root,true);
    }
    let needs_pack = !root.join("assets/catalog.json").is_file() || !pending.is_empty();
    Ok(Runtime { root, needs_pack, public, pending })
}

fn pack_directory(root:&Path)->Vec<PathBuf>{
    let mut files:Vec<_>=fs::read_dir(root).into_iter().flatten().flatten().map(|e|e.path())
        .filter(|p|p.is_file()&&is_pack_file(p)).collect();
    files.sort();
    files
}

pub fn is_pack_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| PACK_EXTENSIONS.iter().any(|v| ext.eq_ignore_ascii_case(v)))
}

pub fn clear_pending() {
    let _ = fs::remove_file(pending_path());
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PackManifest {
    pub format: u32,
    pub kind: String,
    pub chapter: String,
    pub name: String,
    pub version: String,
    pub game: String,
    pub author: String,
    pub description: String,
    pub created_at: String,
    pub files: u64,
    pub bytes: u64,
}
impl Default for PackManifest {
    fn default() -> Self {
        Self {
            format: 1,
            kind: String::new(),
            chapter: String::new(),
            name: "OpPhilon AssetsPack".into(),
            version: "1.0".into(),
            game: "4.1.0".into(),
            author: String::new(),
            description: String::new(),
            created_at: String::new(),
            files: 0,
            bytes: 0,
        }
    }
}

pub fn installed_manifest() -> Option<PackManifest> {
    fs::read(INSTALLED_MANIFEST_FILE)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

#[derive(Clone, Debug)]
pub enum ImportProgress {
    Opening,
    Extracting { done: u64, total: u64, files: usize, total_files: usize, current: String },
    Validating,
    Installing,
    Cleaning,
}

#[derive(Clone, Debug)]
enum WorkerMsg {
    File(PathBuf,usize,usize),
    Progress(ImportProgress),
    Done,
    Failed(String),
}

fn clean_components(name: &str) -> Result<Vec<String>, String> {
    if name.starts_with('/') || name.starts_with('\\') {
        return Err(format!("AssetsPack 包含绝对路径: {name}"));
    }
    let mut parts = Vec::new();
    for part in name.replace('\\', "/").split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') || part.contains('\0') {
            return Err(format!("AssetsPack 包含不安全的路径: {name}"));
        }
        parts.push(part.to_owned());
    }
    Ok(parts)
}

fn is_junk(name: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name);
    name.split('/').any(|p| p == "__MACOSX") || base == ".DS_Store" || base.starts_with("._")
}

fn asset_relative(parts: &[String]) -> Option<String> {
    let at = parts.iter().position(|p| p == "assets")?;
    let rest = &parts[at + 1..];
    if rest.is_empty() { None } else { Some(rest.join("/")) }
}

struct Scan {
    entries: Vec<(usize, String, u64)>,
    total_bytes: u64,
    total_files: usize,
    manifest: PackManifest,
}

fn read_manifest<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    index: usize,
) -> Result<PackManifest, String> {
    let mut entry = archive.by_index(index).map_err(|e| format!("无法读取 AssetsPack 清单  {e}"))?;
    if entry.size() > 1024 * 1024 {
        return Err("AssetsPack 清单文件过大".into());
    }
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut bytes).map_err(|e| format!("无法读取 AssetsPack 清单  {e}"))?;
    let manifest: PackManifest = serde_json::from_slice(&bytes)
        .map_err(|e| format!("AssetsPack 清单格式错误  {e}"))?;
    validate_manifest(manifest)
}

fn validate_manifest(mut manifest: PackManifest) -> Result<PackManifest, String> {
    if manifest.format == 0 {
        manifest.format = 1;
    }
    match manifest.format {
        1 if manifest.kind.is_empty() && manifest.chapter.is_empty() => {},
        2 if manifest.kind=="base" && manifest.chapter.is_empty() => {},
        2 if manifest.kind=="chapter" && chapters::safe_id(&manifest.chapter) => {},
        _ => return Err(format!("不支持的 AssetsPack 格式版本 {} 或无效的章节标识", manifest.format)),
    }
    if manifest.name.trim().is_empty() {
        manifest.name = "OpPhilon AssetsPack".into();
    }
    if manifest.version.trim().is_empty() {
        manifest.version = "1.0".into();
    }
    if manifest.game.trim().is_empty() {
        manifest.game = "4.1.0".into();
    }
    Ok(manifest)
}

fn scan_archive<R: Read + std::io::Seek>(archive: &mut ZipArchive<R>, file: &Path) -> Result<Scan, String> {
    let mut entries = Vec::new();
    let mut total_bytes = 0u64;
    let mut total_files = 0usize;
    let mut seen = HashSet::new();
    let mut has_ui = false;
    let mut has_songs = false;
    let mut manifest_choice: Option<(usize, usize, PackManifest)> = None;
    for index in 0..archive.len() {
        let name = {
            let entry = archive.by_index_raw(index).map_err(|e| format!("无法读取 AssetsPack 目录  {e}"))?;
            let name = entry.name().to_owned();
            if entry.is_dir() || is_junk(&name) {
                continue;
            }
            name
        };
        let parts = clean_components(&name)?;
        if parts.is_empty() {
            continue;
        }
        let manifest_name = parts.last().is_some_and(|p| p.eq_ignore_ascii_case(PACK_MANIFEST_FILE));
        if manifest_name && parts.len() <= 2 {
            let manifest = read_manifest(archive, index)?;
            if manifest_choice.as_ref().is_none_or(|(_, depth, _)| parts.len() < *depth) {
                manifest_choice = Some((index, parts.len(), manifest));
            }
        }
        let Some(rel) = asset_relative(&parts) else { continue };
        if rel.is_empty() {
            continue;
        }
        let entry = archive.by_index_raw(index).map_err(|e| format!("无法读取 AssetsPack 目录  {e}"))?;
        if let Some(mode) = entry.unix_mode()
            && mode & 0o170000 == 0o120000
        {
            return Err(format!("AssetsPack 不能包含符号链接: {rel}"));
        }
        let size = entry.size();
        if !seen.insert(rel.to_ascii_lowercase()) {
            return Err(format!("AssetsPack 包含重复文件: {rel}"));
        }
        if entries.len() >= 300_000 {
            return Err("AssetsPack 文件数量过多".into());
        }
        total_bytes = total_bytes.checked_add(size).ok_or("AssetsPack 大小溢出")?;
        if total_bytes > 64 * 1024 * 1024 * 1024 {
            return Err("AssetsPack 解压后超过 64 GB，已拒绝导入".into());
        }
        has_ui |= rel == "ui" || rel.starts_with("ui/");
        has_songs |= rel == "songs" || rel.starts_with("songs/");
        total_files += 1;
        entries.push((index, rel, size));
    }
    if entries.is_empty() {
        return Err("这不是有效的 AssetsPack：压缩包内没有 assets/ 目录".into());
    }
    let mut manifest = manifest_choice.map(|(_, _, m)| m).unwrap_or_else(|| {
        let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or("AssetsPack");
        PackManifest { name: name.into(), ..Default::default() }
    });
    let chapter = manifest.kind=="chapter";
    let mut missing = Vec::new();
    for required in [
        "catalog.json",
        "collection.json",
        "tips.json",
        "credits.json",
        "avatars.json",
        "font/regular.ttf",
        "font/medium.ttf",
        "font/bold.ttf",
    ] {
        if (!chapter || required=="catalog.json") && !seen.contains(required) {
            missing.push(required);
        }
    }
    if manifest.kind=="base" && !seen.contains("chapters.json") {
        missing.push("chapters.json");
    }
    if !chapter && !has_ui {
        missing.push("ui/");
    }
    if !chapter && !has_songs {
        missing.push("songs/");
    }
    if !missing.is_empty() {
        return Err(format!("AssetsPack 缺少必要资源: {}", missing.join("、")));
    }
    manifest.files = total_files as u64;
    manifest.bytes = total_bytes;
    Ok(Scan { entries, total_bytes, total_files, manifest })
}

fn missing_in_staging(staging: &Path) -> Result<(), String> {
    let assets = staging.join("assets");
    let required = [
        "catalog.json",
        "collection.json",
        "tips.json",
        "credits.json",
        "avatars.json",
        "font/regular.ttf",
        "font/medium.ttf",
        "font/bold.ttf",
    ];
    let mut missing = Vec::new();
    for name in required {
        if !assets.join(name).is_file() {
            missing.push(name);
        }
    }
    for dir in ["ui", "songs"] {
        if !assets.join(dir).is_dir() {
            missing.push(dir);
        }
    }
    if !missing.is_empty() {
        return Err(format!("AssetsPack 缺少必要资源: {}", missing.join("、")));
    }
    Ok(())
}

fn check_reference(assets: &Path, value: &str, context: &str, errors: &mut Vec<String>) {
    if value.is_empty() || errors.len() >= 8 {
        return;
    }
    let normalized = value.replace('\\', "/");
    if clean_components(&normalized).is_err() || Path::new(value).is_absolute() {
        errors.push(format!("{context} 仍引用包外路径: {value}"));
    } else if normalized.starts_with("assets/") {
        let rel = &normalized["assets/".len()..];
        if rel.split('/').any(|p| p == "..") || !assets.join(rel).is_file() {
            errors.push(format!("{context} 引用的文件不存在: {value}"));
        }
    } else if !assets.join(&normalized).is_file() {
        errors.push(format!("{context} 引用的文件不存在: {value}"));
    }
}

fn walk_references(assets: &Path, value: &serde_json::Value, context: &str, errors: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, item) in map {
                if matches!(key.as_str(), "audio" | "cover" | "blur" | "thumb" | "path") {
                    if let Some(text) = item.as_str() {
                        check_reference(assets, text, context, errors);
                    }
                }
                walk_references(assets, item, context, errors);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                walk_references(assets, item, context, errors);
            }
        }
        _ => {}
    }
}

fn validate_staged(staging: &Path, root: &Path, manifest:&PackManifest) -> Result<(), String> {
    if manifest.kind!="chapter" {missing_in_staging(staging)?;}
    let assets = staging.join("assets");
    for (name, optional) in [("catalog.json", false), ("extra/catalog.json", true)] {
        let path = assets.join(name);
        if !path.is_file() {
            if optional {
                continue;
            }
            return Err(format!("AssetsPack 缺少 assets/{name}"));
        }
        let bytes = fs::read(&path).map_err(|e| format!("无法读取 assets/{name}  {e}"))?;
        let json: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| format!("assets/{name} 不是有效的 JSON  {e}"))?;
        if name == "catalog.json" {
            let songs = json.as_array().ok_or("assets/catalog.json 格式错误")?;
            if songs.is_empty() {
                return Err("AssetsPack 的曲目列表为空".into());
            }
        }
        let mut errors = Vec::new();
        walk_references(&assets, &json, name, &mut errors);
        if !errors.is_empty() {
            let more = if errors.len() >= 8 { "（仅显示前 8 项）" } else { "" };
            return Err(format!("AssetsPack 资源不完整：{}{more}", errors.join("；")));
        }
    }
    chapters::validate(root,&assets,manifest)
}

fn timestamp() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

fn cleanup_staging(root: &Path) {
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(".assets-import-") {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
}

/// Extract and validate before replacing only the selected installation.
pub fn import_pack(
    pack: &Path,
    root: &Path,
    report: &mut dyn FnMut(ImportProgress),
) -> Result<PackManifest, String> {
    if !pack.is_file() {
        return Err(format!("找不到 AssetsPack: {}", pack.display()));
    }
    if root.join("src/app.rs").is_file() && root.join("Cargo.toml").is_file(){
        return Err("开发目录中的素材不会被覆盖。请在 Public 版或独立数据目录中导入资源包。".into());
    }
    report(ImportProgress::Opening);
    fs::create_dir_all(root).map_err(|e| format!("无法创建数据目录 {}  {e}", root.display()))?;
    cleanup_staging(root);
    let file = fs::File::open(pack).map_err(|e| format!("无法打开 AssetsPack  {}  {e}", pack.display()))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("AssetsPack 不是有效的 ZIP 压缩包  {e}"))?;
    let scan = scan_archive(&mut archive, pack)?;
    chapters::check_target(root,&scan.manifest)?;
    #[cfg(windows)]
    {
        use windows::{core::HSTRING, Win32::Storage::FileSystem::GetDiskFreeSpaceExW};
        let directory = HSTRING::from(root.as_os_str());
        let mut free = 0u64;
        // The directory and output storage remain live for this synchronous call.
        if unsafe { GetDiskFreeSpaceExW(&directory, Some(&mut free), None, None) }.is_ok() {
            check_space(scan.total_bytes, free)?;
        }
    }
    let staging = root.join(format!(".assets-import-{}-{}", std::process::id(), timestamp()));
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    let staging_assets = staging.join("assets");
    fs::create_dir_all(&staging_assets).map_err(|e| format!("无法创建解压目录  {e}"))?;
    let mut last_report = Instant::now();
    let mut done = 0u64;
    let mut files = 0usize;
    let mut result: Result<PackManifest, String> = (|| {
        for (index, rel, _) in &scan.entries {
            let mut entry = archive.by_index(*index).map_err(|e| format!("无法读取 {rel}  {e}"))?;
            let dest = staging_assets.join(rel);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("无法创建目录  {e}"))?;
            }
            let mut out = fs::File::create(&dest).map_err(|e| format!("无法写入 {rel}  {e}"))?;
            let mut buffer = vec![0u8; 256 * 1024];
            loop {
                let count = entry.read(&mut buffer).map_err(|e| format!("读取 {rel} 失败  {e}"))?;
                if count == 0 {
                    break;
                }
                out.write_all(&buffer[..count]).map_err(|e| format!("写入 {rel} 失败  {e}"))?;
                done += count as u64;
                if last_report.elapsed() >= Duration::from_millis(120) {
                    last_report = Instant::now();
                    report(ImportProgress::Extracting {
                        done,
                        total: scan.total_bytes,
                        files,
                        total_files: scan.total_files,
                        current: rel.clone(),
                    });
                }
            }
            out.flush().map_err(|e| format!("写入 {rel} 失败  {e}"))?;
            files += 1;
            if last_report.elapsed() >= Duration::from_millis(120) {
                last_report = Instant::now();
                report(ImportProgress::Extracting {
                    done,
                    total: scan.total_bytes.max(done),
                    files,
                    total_files: scan.total_files,
                    current: rel.clone(),
                });
            }
        }
        report(ImportProgress::Extracting {
            done: done.max(1),
            total: scan.total_bytes.max(done).max(1),
            files: scan.total_files,
            total_files: scan.total_files,
            current: String::new(),
        });
        report(ImportProgress::Validating);
        validate_staged(&staging,root,&scan.manifest)?;
        let mut manifest = scan.manifest.clone();
        manifest.files = files as u64;
        manifest.bytes = done;
        manifest = validate_manifest(manifest)?;
        report(ImportProgress::Installing);
        let chapter=manifest.kind=="chapter";
        let manifest_json = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
        let assets = if chapter {
            let dir=root.join("chapters");
            fs::create_dir_all(&dir).map_err(|e|format!("无法创建章节目录  {e}"))?;
            fs::write(staging_assets.join(chapters::RECEIPT),&manifest_json)
                .map_err(|e|format!("无法写入章节信息  {e}"))?;
            dir.join(&manifest.chapter)
        } else { root.join("assets") };
        let backup = root.join(format!(".assets-old-{}", timestamp()));
        let had_old = assets.exists();
        if had_old {
            fs::rename(&assets, &backup)
                .map_err(|e| format!("无法替换现有资源，请关闭占用资源的程序后重试  {e}"))?;
        }
        if let Err(e) = crate::mobile::publish_dir(&staging_assets, &assets) {
            if had_old {
                let _ = fs::rename(&backup, &assets);
            }
            return Err(format!("无法安装资源包  {e}"));
        }
        if !chapter && let Err(e) = fs::write(root.join(INSTALLED_MANIFEST_FILE), manifest_json) {
            let _ = fs::remove_dir_all(&assets);
            if had_old {
                let _ = fs::rename(&backup, &assets);
            }
            return Err(format!("无法写入资源包信息  {e}"));
        }
        if had_old {
            report(ImportProgress::Cleaning);
            let _ = fs::remove_dir_all(&backup);
        }
        Ok(manifest)
    })();
    let _ = fs::remove_dir_all(&staging);
    result = result.map_err(|e| format!("导入失败: {e}"));
    result
}

// The shared Noto family is embedded, so the same glyphs work even before
// the first AssetsPack is installed or if its legacy font files are missing.
fn wrap_text(value: &str, size: f32, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut width = 0.;
    for ch in value.chars() {
        let advance = crate::ui::text_width(ch.encode_utf8(&mut [0; 4]), size);
        if ch == '\n' || (width + advance > max_width && !line.is_empty()) {
            lines.push(std::mem::take(&mut line));
            width = 0.;
        }
        if ch != '\n' {
            line.push(ch);
            width += advance;
        }
    }
    if !line.is_empty() { lines.push(line); }
    lines
}

enum State {
    Idle { error: Option<String> },
    Importing { file: PathBuf, index:usize, total:usize, rx: mpsc::Receiver<WorkerMsg>, progress: ImportProgress, started: Instant },
}

fn import_order(files:Vec<PathBuf>,root:&Path)->Result<Vec<PathBuf>,String>{
    // Inspect actual manifests first. A renamed Base ZIP must still install
    // before every chapter, even if the OS returned it last.
    let mut base=None;
    let mut chapters=Vec::new();
    let mut names=HashSet::new();
    for file in files {
        let open=fs::File::open(&file).map_err(|e|format!("无法打开 {}  {e}",file.display()))?;
        let mut archive=ZipArchive::new(open).map_err(|e|format!("不是有效的 ZIP  {}  {e}",file.display()))?;
        let manifest=scan_archive(&mut archive,&file).map_err(|e|format!("{}  {e}",file.display()))?.manifest;
        if manifest.kind=="chapter"{
            if !names.insert(manifest.chapter.to_ascii_lowercase()){
                return Err(format!("选择了多个 {} 章节包，请保留一个版本。",manifest.chapter));
            }
            chapters.push((file,manifest));
        }else if base.replace((file,manifest)).is_some(){
            return Err("一次只能选择一个底包或旧版整包。".into());
        }
    }
    for (_,part) in &chapters{
        if let Some((_,m))=&base{
            if m.kind!="base"||m.game!=part.game||m.version!=part.version{
                return Err(format!("{} 与选择的底包不匹配。",part.chapter));
            }
        }else{
            chapters::check_target(root,part)?;
        }
    }
    Ok(base.into_iter().chain(chapters).map(|(file,_)|file).collect())
}

fn start_import(state:&mut State, files:Vec<PathBuf>,root:PathBuf){
    let Some(file)=files.first().cloned()else{return;};
    let total=files.len();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let run=|| -> Result<(),String>{
            for (i,path) in import_order(files,&root)?.into_iter().enumerate(){
                let _=tx.send(WorkerMsg::File(path.clone(),i+1,total));
                let mut report=|event|{let _=tx.send(WorkerMsg::Progress(event));};
                import_pack(&path,&root,&mut report).map_err(|e|
                    format!("{}  {e}",path.file_name().unwrap_or_default().to_string_lossy()))?;
            }
            Ok(())
        };
        let _=tx.send(match run(){Ok(())=>WorkerMsg::Done,Err(e)=>WorkerMsg::Failed(e)});
    });
    *state = State::Importing { file, index:1,total,rx, progress: ImportProgress::Opening, started: Instant::now() };
}

struct UiAction {
    choose: bool,
    skip: bool,
    announcements:bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
fn check_space(required: u64, available: u64) -> Result<(), String> {
    if required > available {
        let gib = 1073741824.;
        return Err(format!("磁盘空间不足：解压需要 {:.2} GiB，当前可用 {:.2} GiB。",
            required as f64 / gib, available as f64 / gib));
    }
    Ok(())
}

// A single column with a shared left edge, including the action hit boxes.
fn draw_screen(runtime: &Runtime, state: &State) -> UiAction {
    let blue = IMPORT_BLUE;
    clear_background(blue);
    let b = crate::ui::bounds();
    let portrait = b.h > b.w;
    let k = (b.h / 1050.).clamp(1., 1.45);
    let x = b.x + (b.w * if portrait { 0.08 } else { 0.145 }).min(570.);
    let top = b.y + (b.h - 730. * k) * 0.42;
    let width = (b.right() - x - b.w * 0.07).min(1130. * k);
    let line = |s:&str, y:f32, size:f32| crate::ui::fit(s,x,top+(y+size*0.59)*k,size*k,width,WHITE);
    let mut action = UiAction { choose:false, skip:false, announcements:false };
    let busy = matches!(state, State::Importing { .. });
    let extracting = matches!(state, State::Importing { progress: ImportProgress::Extracting { .. }, .. });
    // Keep the two dots and the curve aligned regardless of the CJK font's metrics.
    for y in [52., 115.] { draw_circle(x+10.*k, top+y*k, 8.*k, WHITE); }
    // `:(` normally; reverse the parenthesis into `:)` while extracting.
    let arc = |i:usize| {
        let t = i as f32 / 20. - 1.;
        let offset = if extracting { 73. - 26.*t*t } else { 47. + 26.*t*t };
        vec2(x+offset*k, top+(83.+79.*t)*k)
    };
    for i in 0..40 {
        let (a,b) = (arc(i),arc(i+1));
        draw_line(a.x,a.y,b.x,b.y,7.*k,WHITE);
    }
    let code = match state {
        State::Idle { error } => {
            let existing = runtime.assets_present();
            let low = error.as_ref().is_some_and(|e| e.contains("磁盘空间不足") || e.contains("os error 112"));
            let (heading, hint, code) = if low {
                ("OpPhilon 没有足够的空间解压资源包。", "请清理下方数据目录所在的磁盘，然后重试。", "NOT_ENOUGH_DISK_SPACE")
            } else if error.is_some() {
                ("OpPhilon 无法载入游戏资源。", "请检查资源包是否完整，或选择其他 AssetsPack。", "ASSETS_IMPORT_FAILED")
            } else if existing {
                ("OpPhilon 已安装游戏资源。", "可以单独添加或更新章节包，已安装的其他章节会保留。", "ASSETS_PACK_INSTALLED")
            } else if cfg!(any(target_os = "android", target_os = "ios")) {
                ("请安装必备底包。", "点「选择资源包」同时选取 Base 和所需章节的 ZIP，或将整个 AssetsPacks 文件夹放入下方目录。", "ASSETS_PACK_REQUIRED")
            } else {
                ("请安装必备底包。", "可同时选择或拖入底包和多个章节包，也可以稍后在章节页添加。", "ASSETS_PACK_REQUIRED")
            };
            line(heading,209.,43.);
            for (i,row) in wrap_text(hint,31.*k,width).iter().take(2).enumerate() {
                line(row,285.+i as f32*45.,31.);
            }
            let button = |dx:f32,w:f32,label:&str| {
                let r = Rect::new(x+dx*k,top+402.*k,w*k,74.*k);
                import_button(r,label,27.*k)
            };
            let choose = if cfg!(any(target_os="android",target_os="ios")) { "选择资源包" }
                else if error.is_some() { "重新选择资源包" } else { "选择 AssetsPack" };
            action.choose = button(0.,325.,choose) || is_key_pressed(KeyCode::Enter);
            action.skip = existing && button(351.,270.,"使用现有资源");
            action.announcements=button(if existing {647.}else{351.},221.,"公告列表");
            if let Some(e) = error {
                let brief:String=e.chars().take(240).collect();
                for (i,row) in wrap_text(&brief,23.*k,width).iter().take(3).enumerate() {
                    line(row,509.+i as f32*32.,23.);
                }
            } else {
                line("支持 .zip、.pack 和 .assetspack 文件",516.,23.);
            }
            code
        }
        State::Importing { file, index, total, progress, started, .. } => {
            line(&format!("正在导入资源包    {index} / {total}"),209.,43.);
            line(&file.file_name().unwrap_or_default().to_string_lossy(),285.,31.);
            match progress {
                ImportProgress::Extracting { done,total,files,total_files,current } => {
                    let fraction = *done as f64 / (*total).max(1) as f64;
                    line(&format!("已解压 {:.0}%",(fraction*100.).floor()),390.,38.);
                    line(&format!("{} / {} 个文件    ·    {:.1} / {:.1} MiB",files,total_files,*done as f64/1048576.,*total as f64/1048576.),469.,25.);
                    line(current,518.,23.);
                }
                phase => {
                    let label = match phase {
                        ImportProgress::Opening => "正在读取资源包",
                        ImportProgress::Validating => "正在校验资源",
                        ImportProgress::Installing => "正在安装资源",
                        _ => "正在清理旧资源",
                    };
                    line(&format!("{}{}",label,".".repeat(1+(started.elapsed().as_millis()/400%3) as usize)),390.,38.);
                    line("完成后自动返回游戏，请保持窗口打开。",469.,25.);
                }
            }
            "ASSETS_IMPORTING"
        }
    };
    line(&format!("{}代码：{}",if busy {"状态"} else {"提示"},code),626.,22.);
    line(&format!("数据目录：{}",runtime.root.display()),666.,22.);
    if !busy && !cfg!(any(target_os="android",target_os="ios")) { line("Enter  选择文件       N  公告列表       Esc  退出",707.,21.); }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use zip::{ZipWriter, write::SimpleFileOptions};

    #[test]
    fn checks_uncompressed_space_before_writing() {
        assert!(check_space(1024,1024).is_ok());
        assert!(check_space(3<<30,2<<30).unwrap_err().contains("3.00 GiB"));
    }

    struct TempRoot(PathBuf);
    impl TempRoot {
        fn new(tag: &str) -> Self {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let path = std::env::temp_dir().join(format!("opphilon-pack-{tag}-{}-{stamp}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TempRoot {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn mobile_import_only_picks_an_unambiguous_assets_pack() {
        let temp = TempRoot::new("mobile");
        let root = &temp.0;
        fs::write(root.join("chart.zip"), []).unwrap();
        fs::create_dir(root.join("OpPhilon-AssetsPack-empty.zip")).unwrap();
        assert!(mobile::discover(root,false).is_empty());
        let versioned = root.join("OpPhilon-AssetsPack-4.1.0.zip");
        fs::write(&versioned, []).unwrap();
        assert_eq!(mobile::discover(root,false),[versioned]);
        fs::write(root.join("OpPhilon-AssetsPack-old.pack"), []).unwrap();
        assert!(mobile::discover(root,false).is_empty());
        let exact = root.join("AssetsPack.zip");
        fs::write(&exact, []).unwrap();
        assert_eq!(mobile::discover(root,false),[exact]);
    }

    #[test]
    fn mobile_sees_split_names_in_all_three_places_without_reinstalling() {
        let temp=TempRoot::new("android-root");
        let root=&temp.0;
        crate::mobile::inbox::prepare(root);
        let folder=root.join("AssetsPacks");
        fs::create_dir(&folder).unwrap();
        let base=root.join("Base-4.1.0.zip");
        let part=root.join("Single-4.1.0.zip");
        let extra=folder.join("ExtraSP-4.1.0.zip");
        let base_meta=br#"{"format":2,"kind":"base","version":"4.1.0"}"#;
        let single_meta=br#"{"format":2,"kind":"chapter","chapter":"Single","version":"4.1.0"}"#;
        let sp_meta=br#"{"format":2,"kind":"chapter","chapter":"ExtraSP","version":"4.1.0"}"#;
        for (file,meta) in [(&base,base_meta.as_slice()),(&part,single_meta.as_slice()),(&extra,sp_meta.as_slice())] {
            write_pack(file,&[("assetspack.json",meta.to_vec())]);
        }
        fs::copy(&base,root.join("Packs/OpPhilon-AssetsPack-Base-4.1.0.zip")).unwrap();
        fs::copy(&extra,root.join("Skins/Unrelated.zip")).unwrap();
        fs::write(root.join("AssetsPack.zip"),[]).unwrap();
        for path in ["charts.pez","Christmas.zip","SkinPack.zip","Charts/another.zip","Fonts/font.zip"]{
            fs::write(root.join(path),[]).unwrap();
        }
        assert_eq!(mobile::discover(root,true),[base.clone(),part.clone(),extra.clone()]);
        fs::create_dir_all(root.join("assets")).unwrap();
        fs::write(root.join("assets/catalog.json"),b"[]").unwrap();
        fs::write(root.join("assets/chapters.json"),br#"{"version":"4.1.0","game":"4.1.0","original_count":1,"order":[],
            "chapters":[{"id":"Single","label":"Single","songs":["A"]},{"id":"ExtraSP","label":"SP","songs":["B"]}]}"#).unwrap();
        fs::write(root.join(INSTALLED_MANIFEST_FILE),base_meta).unwrap();
        for (id,meta) in [("Single",single_meta.as_slice()),("ExtraSP",sp_meta.as_slice())]{
            let dir=root.join("chapters").join(id);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("catalog.json"),b"[]").unwrap();
            fs::write(dir.join(chapters::RECEIPT),meta).unwrap();
            if id=="Single" {assert_eq!(mobile::discover(root,true),[extra.clone()]);}
        }
        assert!(mobile::discover(root,true).is_empty());
        assert_eq!(mobile::discover(root,false),[base,part,extra]);
    }

    // A test runner on a device can exercise the production first-run path
    // against an isolated, explicitly flagged copy of the release ZIPs.
    #[cfg(target_os="android")]
    #[test]
    #[ignore="Requires an isolated Android OPPHILON_DATA fixture with split ZIPs"]
    fn android_import_fixture(){
        let Some(dir)=env::var_os("OPPHILON_DATA")else{return;};
        let dir=PathBuf::from(dir);
        assert!(dir.join(".opphilon-test").is_file());
        let runtime=prepare().unwrap();
        assert_eq!(fs::canonicalize(&runtime.root).unwrap(),fs::canonicalize(&dir).unwrap());
        for folder in ["Skins","Charts","Packs","Fonts"]{assert!(runtime.root.join(folder).is_dir());}
        let start=Instant::now();
        let files=import_order(runtime.pending.clone(),&runtime.root).unwrap();
        eprintln!("pending={} preflight={:?}",files.len(),start.elapsed());
        for file in files {
            let m=import_pack(&file,&runtime.root,&mut |_|{}).unwrap();
            eprintln!("installed {:?} {} files {:?} elapsed",file.file_name(),m.files,start.elapsed());
        }
        let data=crate::data::Data::load().unwrap();
        let count=data.chapters.iter().filter(|c|!c.missing()&&!c.community()).count();
        eprintln!("{} songs, {} available collections",data.songs.len(),count);
        assert!(data.songs.iter().any(|s|s.id=="Introduction"));
        assert!(data.songs.iter().any(|s|s.chapter=="ExtraSP"));
        assert!(data.songs.iter().any(|s|s.chapter=="Single"));
        assert!(mobile::discover(&runtime.root,true).is_empty());
    }

    fn write_pack(path: &Path, files: &[(&str, Vec<u8>)]) {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            writer.start_file(*name, SimpleFileOptions::default()).unwrap();
            writer.write_all(data).unwrap();
        }
        let bytes = writer.finish().unwrap().into_inner();
        fs::write(path, bytes).unwrap();
    }

    fn pack_files(catalog: &str) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<(String, Vec<u8>)> = vec![
            ("assetspack.json".into(), br#"{"format":1,"name":"Test Pack","version":"9.9","game":"4.1.0"}"#.to_vec()),
            ("assets/catalog.json".into(), catalog.as_bytes().to_vec()),
            ("assets/collection.json".into(), b"[]".to_vec()),
            ("assets/tips.json".into(), b"[]".to_vec()),
            ("assets/credits.json".into(), b"[]".to_vec()),
            ("assets/avatars.json".into(), b"[]".to_vec()),
            ("assets/licenses.txt".into(), b"test".to_vec()),
            ("assets/font/regular.ttf".into(), b"font".to_vec()),
            ("assets/font/medium.ttf".into(), b"font".to_vec()),
            ("assets/font/bold.ttf".into(), b"font".to_vec()),
            ("assets/ui/pixel.png".into(), b"png".to_vec()),
            ("assets/songs/000/IN.json".into(), b"{}".to_vec()),
        ];
        files.sort();
        files
    }

    fn write_pack_owned(path: &Path, files: &[(String, Vec<u8>)]) {
        let borrowed: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, d)| (n.as_str(), d.clone())).collect();
        write_pack(path, &borrowed);
    }

    fn song(id:&str,chapter:&str)->String {
        let path="assets/songs/000/IN.json";
        serde_json::json!([{"id":id,"chapter":chapter,"title":id,"chapter_label":chapter,
            "composer":"","illustrator":"","audio":path,"cover":path,"thumb":path,"blur":path,
            "preview_start":0.0,"preview_end":1.0,"charts":[{"difficulty":"IN","level":1.0,
            "charter":"","path":path}]}]).to_string()
    }

    #[test]
    fn split_base_only_chapter_replace_and_invalid_updates(){
        let temp=TempRoot::new("chapters");
        let root=temp.0.join("app");
        let folder=temp.0.join("Packs");
        fs::create_dir(&folder).unwrap();
        let base=folder.join("z.zip");
        let chapter=folder.join("a.pack");
        let mut files=pack_files(&song("Introduction","Introduction"));
        let manifest=|kind:&str,id:&str,version:&str|serde_json::json!({
            "format":2,"version":version,"kind":kind,"chapter":id,"game":"4.1.0"}).to_string().into_bytes();
        for (name,data) in &mut files{
            match name.as_str(){
                "assetspack.json"=>*data=manifest("base","","1"),
                "assets/tips.json"|"assets/avatars.json"=>*data=br#"["one"]"#.to_vec(),
                _=>{}
            }
        }
        files.push(("assets/chapters.json".into(),br#"{"version":"1","game":"4.1.0","original_count":2,
            "order":["A","Introduction"],"chapters":[{"id":"Single","label":"Single","songs":["A"]}]}"#.to_vec()));
        write_pack_owned(&base,&files);
        let part=|id:&str,version:&str,music:&str|{
            write_pack(&chapter,&[("assetspack.json",manifest("chapter",id,version)),
                ("assets/catalog.json",song(music,id).into_bytes()),("assets/songs/000/IN.json",b"chapter".to_vec())]);
        };
        part("Single","1","A");
        assert!(import_pack(&chapter,&root,&mut |_|{}).unwrap_err().contains("底包"));
        let order=import_order(mobile::discover(&temp.0,false),&root).unwrap();
        assert_eq!(order,[base.clone(),chapter.clone()]);
        let install=|path:&Path|import_pack(path,&root,&mut |_|{});
        install(&base).unwrap();
        let load=||{
            let mut songs:Vec<crate::data::Song>=serde_json::from_slice(&fs::read(root.join("assets/catalog.json")).unwrap()).unwrap();
            let mount=chapters::mount(&root,&mut songs).unwrap();
            assert_eq!(mount.labels.len(),1);
            assert!(mount.skipped.is_empty());
            songs
        };
        assert_eq!(load()[0].id,"Introduction");
        install(&chapter).unwrap();
        install(&chapter).unwrap();
        install(&base).unwrap();
        let songs=load();
        assert_eq!(songs.len(),2);
        assert_eq!(songs[0].id,"A");
        assert_eq!(songs[0].charts[0].path,"chapters/Single/songs/000/IN.json");
        assert_eq!(fs::read(root.join(&songs[1].cover)).unwrap(),b"{}");
        for (id,v,name) in [("../save","1","A"),("Other","1","A"),("Single","2","A"),("Single","1","X")]{
            part(id,v,name);
            assert!(install(&chapter).is_err());
            assert_eq!(load()[0].id,"A");
            assert_eq!(fs::read(root.join(&songs[0].audio)).unwrap(),b"chapter");
        }
    }

    #[test]
    fn installs_pack_and_replaces_previous_assets() {
        let temp = TempRoot::new("install");
        let pack = temp.0.join("test.assetspack");
        write_pack_owned(&pack, &pack_files(r#"[{"id":"Test.Song.0"}]"#));
        let root = temp.0.join("data");
        fs::create_dir_all(root.join("assets")).unwrap();
        fs::write(root.join("assets/stale.txt"), b"old").unwrap();
        let mut events = Vec::new();
        let manifest = import_pack(&pack, &root, &mut |event| events.push(format!("{event:?}"))).unwrap();
        assert_eq!(manifest.name, "Test Pack");
        assert_eq!(manifest.version, "9.9");
        assert!(root.join("assets/catalog.json").is_file());
        assert!(!root.join("assets/stale.txt").exists());
        assert!(root.join(INSTALLED_MANIFEST_FILE).is_file());
        let saved: PackManifest = serde_json::from_slice(&fs::read(root.join(INSTALLED_MANIFEST_FILE)).unwrap()).unwrap();
        assert_eq!(saved.files, manifest.files);
        assert!(events.iter().any(|e| e.contains("Extracting")));
        assert!(events.iter().any(|e| e.contains("Validating")));
        assert!(events.iter().any(|e| e.contains("Installing")));
        let leftover: Vec<_> = fs::read_dir(&root).unwrap().flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(".assets-"))
            .collect();
        assert!(leftover.is_empty(), "{leftover:?}");
    }

    #[test]
    fn rejects_unsafe_paths_and_missing_required_resources() {
        let temp = TempRoot::new("invalid");
        let root = temp.0.join("data");
        let evil = temp.0.join("evil.zip");
        let mut files = pack_files(r#"[{"id":"Test.Song.0"}]"#);
        files.push(("assets/../evil.txt".into(), b"evil".to_vec()));
        write_pack_owned(&evil, &files);
        let error = import_pack(&evil, &root, &mut |_| {}).err().unwrap();
        assert!(error.contains("不安全的路径"), "{error}");
        assert!(!root.join("assets").exists());
        assert!(!temp.0.join("evil.txt").exists());

        let missing = temp.0.join("missing.zip");
        let files: Vec<_> = pack_files(r#"[{"id":"Test.Song.0"}]"#)
            .into_iter().filter(|(name, _)| name != "assets/font/bold.ttf").collect();
        write_pack_owned(&missing, &files);
        let error = import_pack(&missing, &root, &mut |_| {}).err().unwrap();
        assert!(error.contains("缺少必要资源"), "{error}");
    }

    #[test]
    fn rejects_packs_that_still_reference_external_files() {
        let temp = TempRoot::new("reference");
        let root = temp.0.join("data");
        let pack = temp.0.join("external.zip");
        write_pack_owned(&pack, &pack_files(
            r#"[{"id":"Test.Song.0","audio":"D:/Phigros/AudioClip/music #1.wav"}]"#,
        ));
        let error = import_pack(&pack, &root, &mut |_| {}).err().unwrap();
        assert!(error.contains("包外路径"), "{error}");
        assert!(!root.join("assets").exists());
    }

    #[test]
    fn import_reports_an_unsupported_manifest_format() {
        let temp = TempRoot::new("format");
        let pack = temp.0.join("future.zip");
        let mut files = pack_files(r#"[{"id":"Test.Song.0"}]"#);
        let manifest = files.iter().position(|(name, _)| name == "assetspack.json").unwrap();
        files[manifest].1 = br#"{"format":99,"name":"Future"}"#.to_vec();
        write_pack_owned(&pack, &files);
        let error = import_pack(&pack, &temp.0.join("data"), &mut |_| {}).err().unwrap();
        assert!(error.contains("不支持的 AssetsPack 格式版本"), "{error}");
    }
}

fn poll_worker(state: &mut State) -> Result<bool, ()> {
    use std::sync::mpsc::TryRecvError;
    let mut messages = Vec::new();
    let mut disconnected = false;
    if let State::Importing { rx, .. } = &state {
        loop {
            match rx.try_recv() {
                Ok(message) => messages.push(message),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
    }
    for message in messages {
        match message {
            WorkerMsg::File(path,i,n)=>{
                if let State::Importing{file,index,total,..}=state{
                    *file=path;*index=i;*total=n;
                }
            }
            WorkerMsg::Progress(progress) => {
                if let State::Importing { progress: current, .. } = state {
                    *current = progress;
                }
            }
            WorkerMsg::Done => return Ok(true),
            WorkerMsg::Failed(error) => {
                clear_pending();
                *state = State::Idle { error: Some(error) };
            }
        }
    }
    if disconnected && matches!(state, State::Importing { .. }) {
        clear_pending();
        *state = State::Idle { error: Some("导入线程意外终止，请重试".into()) };
    }
    Ok(false)
}

/// Explain a platform storage error even before the asset tree is available.
#[cfg(any(target_os="android",target_os="ios"))]
pub(crate) async fn retry_storage(reason:&str)->bool{
    use crate::ui::{self,Plate};
    ui::set_layout(Layout::Wide);
    loop{
        clear_background(color_u8!(0,105,192,255));
        ui::begin();
        ui::label("无法访问 OpPhilon 数据目录",226.,183.,44.,WHITE);
        for (n,line) in wrap_text(reason,25.,1110.).iter().take(5).enumerate(){
            ui::label(line,226.,265.+n as f32*36.,25.,WHITE);
        }
        ui::fit("请检查存储空间和目录权限。如果文件夹是从电脑复制的，请先备份文件，",226.,488.,27.,1134.,WHITE);
        ui::fit("再让应用自行创建 OpPhilon 目录，并通过「系统文件」导入。",226.,536.,27.,1134.,WHITE);
        let retry=Plate::new(222.,624.,249.,77.);
        retry.fill(WHITE);retry.caption("重试",28.,ui::INK);
        if retry.clicked()||is_key_pressed(KeyCode::Enter){ui::cancel_pointer();return true;}
        if ui::escape()||is_quit_requested(){return false;}
        next_frame().await;
    }
}

/// First-run import screen. Returns true when assets are ready to load.
pub async fn import_screen(
    runtime: &Runtime,
    mut files: Vec<PathBuf>,
    initial_error: Option<String>,
) -> bool {
    crate::ui::set_layout(Layout::Wide);
    let _ = env::set_current_dir(&runtime.root);
    let allow_return=initial_error.is_none();
    let mut state = State::Idle { error: initial_error };
    let mut picker=Picker::default();
    let mut board=Board::default();
    loop {
        clear_background(BLACK);
        crate::ui::begin();
        if is_quit_requested() {
            return false;
        }
        if board.visible(){
            board.import_screen();
            if is_key_pressed(KeyCode::F12) {
                let _=fs::create_dir_all("preview");
                crate::ui::opaque_frame().export_png("preview/assets-announcements.png");
            }
            next_frame().await;
            continue;
        }
        if picker.active(){
            crate::ui::full_gradient(color_u8!(49,101,147,255),color_u8!(18,32,55,255));
            if let Some(chosen)=picker.show(){files=chosen;}
            next_frame().await;
            continue;
        }
        if matches!(state, State::Idle { .. }) && is_key_pressed(KeyCode::Escape) {
            crate::assets_pack::clear_pending();
            return allow_return&&runtime.assets_present();
        }
        for dropped in get_dropped_files() {
            let Some(path) = dropped.path else { continue };
            if !matches!(state, State::Idle { .. }) {
                continue;
            }
            if path.is_dir(){
                files.extend(pack_directory(&path));
            }else if is_pack_file(&path) {
                files.push(path);
            } else {
                state = State::Idle { error: Some("请导入 .zip、.pack 或 .assetspack 格式的 AssetsPack".into()) };
            }
        }
        if matches!(state, State::Idle { .. }) && !files.is_empty() {
            start_import(&mut state, std::mem::take(&mut files), runtime.root.clone());
        }
        let action = draw_screen(runtime, &state);
        if matches!(state,State::Idle{..}) && (action.announcements||is_key_pressed(KeyCode::N)){
            board.open_import();
        }
        if action.choose && matches!(state, State::Idle { .. }) {
            picker.open(Kind::Packs);
        }
        if action.skip && matches!(state, State::Idle { .. }) {
            clear_pending();
            return allow_return||crate::data::Data::load().is_ok();
        }
        match poll_worker(&mut state) {
            Ok(true) => {
                clear_pending();
                return true;
            }
            Ok(false) => {}
            Err(()) => return false,
        }
        if is_key_pressed(KeyCode::F12) {
            let _ = fs::create_dir_all("preview");
            get_screen_data().export_png("preview/assets-import.png");
        }
        next_frame().await;
    }
}
