//! Public builds ship without the copyrighted game assets. This module picks
//! a writable data root, shows the AssetsPack importer when that root has no
//! assets yet, and extracts a self-contained `assets/` tree from a pack.
//!
//! The rest of the game keeps using its existing relative paths: after
//! `prepare()` the process working directory is the data root, so `assets/`,
//! `save/` and the Phira package store all live next to the imported pack.

use crate::ui::Layout;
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

const PACK_MANIFEST_FILE: &str = "assetspack.json";
const INSTALLED_MANIFEST_FILE: &str = "assets-pack.json";
pub const PACK_EXTENSIONS: &[&str] = &["zip", "pack", "assetspack"];
const EMBEDDED_FONT: &[u8] = include_bytes!("../public/NotoSansSC-VF.ttf");

#[derive(Clone, Debug)]
pub struct Runtime {
    /// Writable data root used for assets, saves and Phira packages.
    pub root: PathBuf,
    /// The importer must run before the normal game can load.
    pub needs_pack: bool,
    /// True when this is not the development working tree.
    pub public: bool,
    /// A pack staged from Settings or passed with --import/--pack.
    pub pending_pack: Option<PathBuf>,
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

/// Resolve the data root and switch the process working directory into it.
/// A developer checkout with `assets/catalog.json` keeps using that checkout.
pub fn prepare() -> Result<Runtime, String> {
    let args = env::args().collect::<Vec<_>>();
    let force_public = cfg!(feature = "public") || args.iter().any(|a| a == "--public");
    let data_dir = arg_value(&args, &["--data-dir"]);
    let import_arg = arg_value(&args, &["--import", "--pack"]);
    let cwd = env::current_dir().map_err(|e| format!("无法读取当前目录  {e}"))?;
    let local_assets = cwd.join("assets/catalog.json").is_file();
    let public = if !force_public && data_dir.is_none() && local_assets {
        false
    } else {
        let root = if let Some(dir) = data_dir {
            absolute(&PathBuf::from(dir), &cwd)
        } else {
            default_data_root()
        };
        fs::create_dir_all(&root).map_err(|e| format!("无法创建数据目录 {}  {e}", root.display()))?;
        env::set_current_dir(&root).map_err(|e| format!("无法进入数据目录 {}  {e}", root.display()))?;
        true
    };
    let root = env::current_dir().map_err(|e| format!("无法读取数据目录  {e}"))?;
    let mut pending = read_pending_path(&root);
    if let Some(file) = import_arg {
        let file = absolute(&PathBuf::from(file), &cwd);
        if !file.is_file() {
            return Err(format!("找不到 AssetsPack: {}", file.display()));
        }
        pending = Some(file);
    }
    let needs_pack = !root.join("assets/catalog.json").is_file() || pending.is_some();
    Ok(Runtime { root, needs_pack, public, pending_pack: pending })
}

/// Native picker used by both the import screen and Settings.
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub fn pick_pack() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("选择 OpPhilon AssetsPack")
        .add_filter("OpPhilon AssetsPack", PACK_EXTENSIONS)
        .pick_file()
}

// The mobile builds have no desktop picker. Look only in the app's own
// directory when the player explicitly requests an import. An exact name
// wins over versioned packs, so the choice is independent of directory order.
#[cfg(any(test, target_os = "android", target_os = "ios"))]
fn mobile_pack_in(root: &Path) -> Option<PathBuf> {
    for ext in PACK_EXTENSIONS {
        let path = root.join(format!("AssetsPack.{ext}"));
        if path.is_file() { return Some(path); }
    }
    let mut packs = fs::read_dir(root).ok()?.flatten().map(|entry| entry.path()).filter(|path| {
        path.file_name().and_then(|s| s.to_str()).is_some_and(|s| s.starts_with("OpPhilon-AssetsPack-"))
            && is_pack_file(path) && path.is_file()
    });
    let first = packs.next()?;
    packs.next().is_none().then_some(first)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn pick_pack() -> Option<PathBuf> {
    let root = env::current_dir().ok()?;
    let pack = mobile_pack_in(&root);
    #[cfg(target_os = "ios")]
    if pack.is_none() && let Some(parent) = root.parent() && parent.ends_with("Documents") {
        return mobile_pack_in(parent);
    }
    pack
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux",
              target_os = "android", target_os = "ios")))]
pub fn pick_pack() -> Option<PathBuf> {
    None
}

pub fn is_pack_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| PACK_EXTENSIONS.iter().any(|v| ext.eq_ignore_ascii_case(v)))
}

/// Remember a pack for the next launch. Used by the Settings entry to avoid
/// replacing files that the running game may still have open.
pub fn stage_pack(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("找不到选择的 AssetsPack".into());
    }
    if !is_pack_file(path) {
        return Err("请选择 .zip、.pack 或 .assetspack 格式的 AssetsPack".into());
    }
    let path = fs::canonicalize(path).map_err(|e| format!("无法读取资源包路径  {e}"))?;
    let file = pending_path();
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("无法保存资源包选择  {e}"))?;
    }
    fs::write(&file, path.to_string_lossy().as_bytes()).map_err(|e| format!("无法保存资源包选择  {e}"))
}

pub fn clear_pending() {
    let _ = fs::remove_file(pending_path());
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PackManifest {
    pub format: u32,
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
    if manifest.format != 1 {
        return Err(format!("不支持的 AssetsPack 格式版本 {}", manifest.format));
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
        if !seen.insert(rel.clone()) {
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
        if !seen.contains(required) {
            missing.push(required);
        }
    }
    if !has_ui {
        missing.push("ui/");
    }
    if !has_songs {
        missing.push("songs/");
    }
    if !missing.is_empty() {
        return Err(format!("AssetsPack 缺少必要资源: {}", missing.join("、")));
    }
    let mut manifest = manifest_choice.map(|(_, _, m)| m).unwrap_or_else(|| {
        let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or("AssetsPack");
        PackManifest { name: name.into(), ..Default::default() }
    });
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
    if normalized.starts_with("assets/") {
        let rel = &normalized["assets/".len()..];
        if rel.split('/').any(|p| p == "..") || !assets.join(rel).is_file() {
            errors.push(format!("{context} 引用的文件不存在: {value}"));
        }
    } else if Path::new(value).is_absolute() || normalized.contains(':') {
        errors.push(format!("{context} 仍引用包外路径: {value}"));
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

fn validate_staged(staging: &Path) -> Result<(), String> {
    missing_in_staging(staging)?;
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
    Ok(())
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

/// Extract, validate and atomically install an AssetsPack into `root/assets`.
pub fn import_pack(
    pack: &Path,
    root: &Path,
    report: &mut dyn FnMut(ImportProgress),
) -> Result<PackManifest, String> {
    if !pack.is_file() {
        return Err(format!("找不到 AssetsPack: {}", pack.display()));
    }
    report(ImportProgress::Opening);
    fs::create_dir_all(root).map_err(|e| format!("无法创建数据目录 {}  {e}", root.display()))?;
    cleanup_staging(root);
    let file = fs::File::open(pack).map_err(|e| format!("无法打开 AssetsPack  {}  {e}", pack.display()))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("AssetsPack 不是有效的 ZIP 压缩包  {e}"))?;
    let scan = scan_archive(&mut archive, pack)?;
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
        validate_staged(&staging)?;
        let mut manifest = scan.manifest.clone();
        manifest.files = files as u64;
        manifest.bytes = done;
        manifest = validate_manifest(manifest)?;
        report(ImportProgress::Installing);
        let assets = root.join("assets");
        let backup = root.join(format!(".assets-old-{}", timestamp()));
        let had_old = assets.exists();
        if had_old {
            fs::rename(&assets, &backup)
                .map_err(|e| format!("无法替换现有资源，请关闭占用资源的程序后重试  {e}"))?;
        }
        if let Err(e) = fs::rename(&staging_assets, &assets) {
            if had_old {
                let _ = fs::rename(&backup, &assets);
            }
            return Err(format!("无法安装资源包  {e}"));
        }
        let manifest_json = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
        if let Err(e) = fs::write(root.join(INSTALLED_MANIFEST_FILE), manifest_json) {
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
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    } else {
        let _ = fs::remove_dir_all(&staging);
    }
    result = result.map_err(|e| format!("导入失败: {e}"));
    result
}

fn text_width(font: Option<&Font>, text: &str, size: f32) -> f32 {
    if text.is_empty() {
        return 0.;
    }
    measure_text(text, font, size.max(1.) as u16, 1.0).width
}

fn text(
    font: Option<&Font>,
    value: &str,
    x: f32,
    y: f32,
    size: f32,
    color: Color,
    align: f32,
    max_width: f32,
) {
    if value.is_empty() || color.a <= 0.001 {
        return;
    }
    let width = text_width(font, value, size);
    let scale = if max_width > 0. && width > max_width { max_width / width.max(0.001) } else { 1. };
    let x = x - width * scale * align;
    let params = TextParams { font, font_size: size.max(1.) as u16, font_scale: scale, color, ..Default::default() };
    // `draw_text_ex` treats y as the baseline; this helper consistently places
    // the top of the glyph box at y so layouts stay readable.
    draw_text_ex(value, x, y + size * scale, params);
}

fn wrap_text(font: Option<&Font>, value: &str, size: f32, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for ch in value.chars() {
        if ch == '\n' {
            lines.push(std::mem::take(&mut line));
            continue;
        }
        let mut candidate = line.clone();
        candidate.push(ch);
        if text_width(font, &candidate, size) > max_width && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        line.push(ch);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

struct ImportScreen {
    font: Option<Font>,
}
impl ImportScreen {
    fn new() -> Self {
        // Prefer the native regular weight; the bundled variable font defaults to Thin.
        let font = env::var_os("WINDIR").and_then(|dir| fs::read(PathBuf::from(dir).join("Fonts/msyh.ttc")).ok())
            .and_then(|bytes| load_ttf_font_from_bytes(&bytes).ok())
            .or_else(|| load_ttf_font_from_bytes(EMBEDDED_FONT).ok());
        Self { font }
    }
    fn font(&self) -> Option<&Font> {
        self.font.as_ref()
    }
}

enum State {
    Idle { error: Option<String> },
    Importing { file: PathBuf, rx: mpsc::Receiver<WorkerMsg>, progress: ImportProgress, started: Instant },
}

fn start_import(state: &mut State, file: PathBuf, root: PathBuf) {
    if !file.is_file() {
        *state = State::Idle { error: Some(format!("找不到所选 AssetsPack: {}", file.display())) };
        return;
    }
    let (tx, rx) = mpsc::channel();
    let pack = file.clone();
    std::thread::spawn(move || {
        let progress_tx = tx.clone();
        let mut report = |event| {
            let _ = progress_tx.send(WorkerMsg::Progress(event));
        };
        let outcome = import_pack(&pack, &root, &mut report);
        match outcome {
            Ok(_manifest) => {
                let _ = tx.send(WorkerMsg::Done);
            }
            Err(error) => {
                let _ = tx.send(WorkerMsg::Failed(error));
            }
        }
    });
    *state = State::Importing { file, rx, progress: ImportProgress::Opening, started: Instant::now() };
}

struct UiAction {
    choose: bool,
    skip: bool,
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
fn draw_screen(screen: &ImportScreen, runtime: &Runtime, state: &State) -> UiAction {
    let blue = color_u8!(0, 119, 212, 255);
    clear_background(blue);
    let b = crate::ui::bounds();
    let font = screen.font();
    let portrait = b.h > b.w;
    let k = (b.h / 1050.).clamp(1., 1.45);
    let x = b.x + (b.w * if portrait { 0.08 } else { 0.145 }).min(570.);
    let top = b.y + (b.h - 730. * k) * 0.42;
    let width = (b.right() - x - b.w * 0.07).min(1130. * k);
    let line = |s:&str, y:f32, size:f32| text(font,s,x,top+y*k,size*k,WHITE,0.,width);
    let mut action = UiAction { choose:false, skip:false };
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
                ("OpPhilon 已安装游戏资源。", "你可以更换 AssetsPack，也可以继续使用现有资源。", "ASSETS_PACK_INSTALLED")
            } else if cfg!(any(target_os = "android", target_os = "ios")) {
                ("OpPhilon 找不到游戏资源。", "将 AssetsPack.zip 放入下方数据目录，然后点按「读取资源包」。", "ASSETS_PACK_REQUIRED")
            } else {
                ("OpPhilon 找不到游戏资源。", "将 AssetsPack 拖到此窗口，或选择本地文件。导入完成后，游戏会自动启动。", "ASSETS_PACK_REQUIRED")
            };
            line(heading,209.,43.);
            for (i,row) in wrap_text(font,hint,31.*k,width).iter().take(2).enumerate() {
                line(row,285.+i as f32*45.,31.);
            }
            let button = |dx:f32,w:f32,label:&str| {
                let r = Rect::new(x+dx*k,top+402.*k,w*k,74.*k);
                let hover = r.contains(crate::ui::mouse());
                if hover { draw_rectangle(r.x,r.y,r.w,r.h,WHITE); }
                draw_rectangle_lines(r.x,r.y,r.w,r.h,4.*k,WHITE);
                text(font,label,r.center().x,r.center().y-17.*k,27.*k,if hover {blue} else {WHITE},0.5,r.w-26.*k);
                crate::ui::activated(|p|r.contains(p))
            };
            let choose = if cfg!(any(target_os="android",target_os="ios")) { "读取资源包" }
                else if error.is_some() { "重新选择资源包" } else { "选择 AssetsPack" };
            action.choose = button(0.,325.,choose) || is_key_pressed(KeyCode::Enter);
            action.skip = existing && button(351.,270.,"使用现有资源");
            if let Some(e) = error {
                let brief:String=e.chars().take(240).collect();
                for (i,row) in wrap_text(font,&brief,23.*k,width).iter().take(3).enumerate() {
                    line(row,509.+i as f32*32.,23.);
                }
            } else {
                line("支持 .zip、.pack 和 .assetspack 文件",516.,23.);
            }
            code
        }
        State::Importing { file, progress, started, .. } => {
            line("OpPhilon 正在导入游戏资源。",209.,43.);
            line("完成后游戏会自动启动。请保持窗口打开。",285.,31.);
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
                    line(&file.file_name().unwrap_or_default().to_string_lossy(),469.,25.);
                }
            }
            "ASSETS_IMPORTING"
        }
    };
    line(&format!("{}代码：{}",if busy {"状态"} else {"提示"},code),626.,22.);
    line(&format!("数据目录：{}",runtime.root.display()),666.,22.);
    if !busy && !cfg!(any(target_os="android",target_os="ios")) { line("Enter  选择文件       Esc  退出",707.,21.); }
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
        assert_eq!(mobile_pack_in(root), None);
        let versioned = root.join("OpPhilon-AssetsPack-4.1.0.zip");
        fs::write(&versioned, []).unwrap();
        assert_eq!(mobile_pack_in(root), Some(versioned));
        fs::write(root.join("OpPhilon-AssetsPack-old.pack"), []).unwrap();
        assert_eq!(mobile_pack_in(root), None);
        let exact = root.join("AssetsPack.zip");
        fs::write(&exact, []).unwrap();
        assert_eq!(mobile_pack_in(root), Some(exact));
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

/// First-run import screen. Returns true when assets are ready to load.
pub async fn import_screen(
    runtime: &Runtime,
    mut auto_pack: Option<PathBuf>,
    initial_error: Option<String>,
) -> bool {
    crate::ui::set_layout(Layout::Wide);
    let _ = env::set_current_dir(&runtime.root);
    let screen = ImportScreen::new();
    let mut state = State::Idle { error: initial_error };
    loop {
        clear_background(BLACK);
        crate::ui::begin();
        if is_quit_requested() {
            return false;
        }
        if matches!(state, State::Idle { .. }) && is_key_pressed(KeyCode::Escape) {
            crate::assets_pack::clear_pending();
            return false;
        }
        for dropped in get_dropped_files() {
            let Some(path) = dropped.path else { continue };
            if !matches!(state, State::Idle { .. }) {
                continue;
            }
            if is_pack_file(&path) {
                auto_pack = Some(path);
            } else {
                state = State::Idle { error: Some("请导入 .zip、.pack 或 .assetspack 格式的 AssetsPack".into()) };
            }
        }
        if matches!(state, State::Idle { .. })
            && let Some(path) = auto_pack.take()
        {
            start_import(&mut state, path, runtime.root.clone());
        }
        let action = draw_screen(&screen, runtime, &state);
        if action.choose && matches!(state, State::Idle { .. }) {
            if let Some(path) = pick_pack() {
                start_import(&mut state, path, runtime.root.clone());
            } else if cfg!(any(target_os="android",target_os="ios")) {
                state = State::Idle { error: Some("未找到唯一的资源包。请将要导入的文件命名为 AssetsPack.zip，放入下方数据目录后重试。".into()) };
            }
        }
        if action.skip && matches!(state, State::Idle { .. }) {
            clear_pending();
            return true;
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
