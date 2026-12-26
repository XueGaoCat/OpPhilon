//! Version 2 keeps every optional pack in its own directory. The base
//! index defines the order, so installation order never changes the deck.
use super::{PackManifest, clean_components};
use crate::data::Song;
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

const INDEX: &str = "chapters.json";
pub(super) const RECEIPT: &str = ".opphilon-pack.json";

#[derive(Deserialize)]
struct Index {
    version: String,
    game: String,
    original_count: usize,
    order: Vec<String>,
    chapters: Vec<Chapter>,
    #[serde(default)]
    media: HashMap<String, String>,
}
#[derive(Deserialize)]
struct Chapter {
    id: String,
    label: String,
    songs: Vec<String>,
}

pub(super) fn safe_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        && !matches!(id, "Phira" | "Custom" | "Introduction" | "AllSong" | "Base")
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let data = fs::read(path).map_err(|e| format!("读取 {} 失败  {e}", path.display()))?;
    serde_json::from_slice(&data).map_err(|e| format!("{} 格式错误  {e}", path.display()))
}

impl Index {
    fn check(&self, base: &[Song]) -> Result<(), String> {
        let mut ids = HashSet::new();
        let mut songs = HashSet::new();
        if base.is_empty() || !base.iter().any(|s| s.id == "Introduction")
            || base.iter().any(|s| s.chapter != "Introduction" || s.charts.is_empty() || !songs.insert(s.id.as_str()))
        {
            return Err("底包缺少有效的教学谱面".into());
        }
        for group in &self.chapters {
            if !safe_id(&group.id) || !ids.insert(group.id.to_ascii_lowercase())
                || group.songs.is_empty() || group.songs.iter().any(|s| s.is_empty() || !songs.insert(s))
            {
                return Err(format!("底包的章节索引无效或 ID 重复  {}", group.id));
            }
        }
        if self.chapters.is_empty() || self.original_count > self.order.len()
            || self.order.len() != songs.len() || self.order.iter().any(|s| !songs.remove(s.as_str()))
        {
            return Err("底包的曲目顺序与章节索引不一致".into());
        }
        for (path, id) in &self.media {
            if !(path.starts_with("assets/sfx/") || path.starts_with("assets/video/"))
                || clean_components(path)?.len() != 3 || !self.chapters.iter().any(|c| &c.id == id)
            {
                return Err(format!("无效的章节媒体路径  {path}"));
            }
        }
        Ok(())
    }

    fn compatible(&self, manifest: &PackManifest) -> Result<(), String> {
        if manifest.format != 2 || manifest.version != self.version || manifest.game != self.game {
            return Err(format!("资源包版本不匹配。需要 {} 版，当前选择的是 {} 版。", self.version, manifest.version));
        }
        Ok(())
    }

    fn chapter(&self, manifest: &PackManifest) -> Result<&Chapter, String> {
        self.compatible(manifest)?;
        self.chapters.iter().find(|c| c.id == manifest.chapter && manifest.kind == "chapter")
            .ok_or_else(|| format!("底包中没有章节 {}",manifest.chapter))
    }
}

fn installed_index(root: &Path) -> Result<Index, String> {
    let path = root.join("assets").join(INDEX);
    if !path.is_file() || !root.join("assets/catalog.json").is_file() {
        return Err("请先安装匹配的必备底包，也可以同时选择底包和章节包。".into());
    }
    read(&path)
}

pub(super) fn check_target(root: &Path, manifest: &PackManifest) -> Result<(), String> {
    if manifest.kind == "chapter" {
        installed_index(root)?.chapter(manifest)?;
        if root.join("chapters").is_symlink() {
            return Err("章节安装目录不能是符号链接".into());
        }
    }
    Ok(())
}

fn chapter_catalog(path: &Path, chapter: &Chapter) -> Result<Vec<Song>, String> {
    let songs: Vec<Song> = read(&path.join("catalog.json"))?;
    if songs.len() != chapter.songs.len() || songs.iter().zip(&chapter.songs)
        .any(|(s, expected)| &s.id != expected || s.chapter != chapter.id || s.charts.is_empty())
    {
        return Err(format!("{} 的曲目与底包索引不匹配，请使用配套的章节包。", chapter.id));
    }
    Ok(songs)
}

/// Called before touching the existing installation.
pub(super) fn validate(root: &Path, assets: &Path, manifest: &PackManifest) -> Result<(), String> {
    if manifest.format == 1 {
        if assets.join(INDEX).exists() {
            return Err("章节索引需要第 2 版资源包清单".into());
        }
        return Ok(());
    }
    if assets.join("extra/catalog.json").exists() || assets.join(RECEIPT).exists() {
        return Err("分包内含有旧版目录或保留文件".into());
    }
    if manifest.kind == "base" {
        let index: Index = read(&assets.join(INDEX))?;
        index.compatible(manifest)?;
        let songs: Vec<Song> = read(&assets.join("catalog.json"))?;
        index.check(&songs)?;
        let _: Vec<crate::data::FileEntry> = read(&assets.join("collection.json"))?;
        let _: Vec<String> = read(&assets.join("credits.json"))?;
        for file in ["tips.json", "avatars.json"] {
            if read::<Vec<String>>(&assets.join(file))?.is_empty() {
                return Err(format!("底包的 {file} 为空"));
            }
        }
        if assets.join("song_order.json").is_file() {
            let _: Vec<String> = read(&assets.join("song_order.json"))?;
        }
    } else {
        let index = installed_index(root)?;
        let chapter = index.chapter(manifest)?;
        let mut songs = chapter_catalog(assets, chapter)?;
        relocate(&mut songs, &chapter.id)?;
        for (path, owner) in &index.media {
            if owner == &chapter.id && !assets.join(path.strip_prefix("assets/").ok_or("无效的媒体路径")?).is_file() {
                return Err(format!("章节包缺少 {path}"));
            }
        }
    }
    Ok(())
}

fn relocate(songs: &mut [Song], id: &str) -> Result<(), String> {
    let mount = |path: &mut String| -> Result<(), String> {
        let rel = path.strip_prefix("assets/").ok_or_else(|| format!("无效的章节资源路径  {path}"))?;
        if clean_components(rel)?.is_empty() {
            return Err(format!("无效的章节资源路径  {path}"));
        }
        *path = format!("chapters/{id}/{rel}");
        Ok(())
    };
    for song in songs {
        for path in [&mut song.cover, &mut song.blur, &mut song.thumb, &mut song.audio] {
            mount(path)?;
        }
        for variant in &mut song.variants {
            mount(&mut variant.audio)?;
        }
        for chart in song.charts.iter_mut().chain(song.variants.iter_mut().flat_map(|v| &mut v.charts)) {
            mount(&mut chart.path)?;
            for path in [&mut chart.cover, &mut chart.blur, &mut chart.audio].into_iter().flatten() {
                mount(path)?;
            }
        }
    }
    Ok(())
}

pub(crate) struct Mounted {
    pub originals: usize,
    pub labels: Vec<(String, String)>,
    pub media: HashMap<String, String>,
    pub skipped: Vec<String>,
}

pub(crate) fn mount(root: &Path, songs: &mut Vec<Song>) -> Result<Mounted, String> {
    let mut result = Mounted {
        originals: songs.len(), labels: vec![], media: HashMap::new(), skipped: vec![],
    };
    if !root.join("assets").join(INDEX).is_file() {
        return Ok(result);
    }
    let index = installed_index(root)?;
    index.check(songs)?;
    for group in &index.chapters {
        result.labels.push((group.id.clone(), group.label.clone()));
        let directory = root.join("chapters").join(&group.id);
        if !directory.is_dir() { continue; }
        let load = || {
            let manifest: PackManifest = read(&directory.join(RECEIPT))?;
            if manifest.chapter != group.id { return Err("章节目录与清单不符".to_string()); }
            index.chapter(&manifest)?;
            let mut chapter = chapter_catalog(&directory, group)?;
            relocate(&mut chapter, &group.id)?;
            Ok(chapter)
        };
        match load() {
            Ok(items) => {
                songs.extend(items);
                for (path, owner) in &index.media {
                    if owner == &group.id {
                        if let Some(rel) = path.strip_prefix("assets/") {
                            result.media.insert(path.clone(),format!("chapters/{owner}/{rel}"));
                        }
                    }
                }
            }
            Err(reason) => {
                eprintln!("跳过未匹配的章节 {}  {reason}", group.id);
                result.skipped.push(group.id.clone());
            }
        }
    }
    let ranks: HashMap<_, _> = index.order.iter().enumerate().map(|(i,id)|(id,i)).collect();
    songs.sort_by_key(|s| ranks[&s.id]);
    result.originals = songs.iter().take_while(|s| ranks[&s.id] < index.original_count).count();
    Ok(result)
}
