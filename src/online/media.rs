//! Convert a selected difficulty to a portable identity. Only a custom chart
//! may be packed. Catalog and Phira picks are always references.
use super::transport::Access;
use crate::{
    data::{self, Chart, Song},
    phira::{self, Depot, Progress},
    play::Play,
};
use opphilon_room::*;
use reqwest::blocking::{Client, Response};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tempfile::{NamedTempFile, TempDir, TempPath};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

type Result<T> = std::result::Result<T, String>;
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
#[derive(Clone)]
pub(super) struct Local {
    pub song: Song,
    pub diff: usize,
    pub branch: Option<usize>,
    pub index: Option<usize>,
}
impl Local {
    pub fn files(&self) -> Result<(&Chart, &str)> {
        if let Some(letter) = self.branch {
            return self
                .song
                .branch(self.diff, letter)
                .ok_or_else(|| "缺少指定的分支谱面".into());
        }
        let chart = self.song.charts.get(self.diff).ok_or("没有对应的难度")?;
        Ok((chart, self.song.track(self.diff)))
    }
    fn fingerprint(&self) -> Result<String> {
        let (chart, audio) = self.files()?;
        let mut hash = Sha256::new();
        hash.update(b"opphilon-gameplay-1");
        hash.update(chart.offset.to_le_bytes());
        hash.update(chart.aspect_ratio.to_le_bytes());
        hash.update([chart.speed_170 as u8, chart.force_aspect_ratio as u8]);
        let bytes = fs::read(&chart.path).map_err(|_| "无法读取谱面文件")?;
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(&bytes);
        if let Some(file) = crate::play::sidecar_for(&chart.path, &bytes)? {
            add_file(&mut hash, &file)?;
        } else {
            hash.update(0u64.to_le_bytes());
        }
        add_file(&mut hash, &data::resolve_audio(audio))?;
        Ok(format!("{:x}", hash.finalize()))
    }
    pub fn load(&self, fingerprint: &str, mirror: bool) -> Result<Play> {
        if self.fingerprint()? != fingerprint {
            return Err("文件发生变化，请重新获取本局版本".into());
        }
        let (chart, _) = self.files()?;
        let mut play = Play::load_file(&chart.path, chart.offset, chart.speed_170)?;
        play.set_community(matches!(chart.source.as_str(), "Phira" | data::CUSTOM));
        play.set_mirror(mirror);
        play.set_chart_aspect(chart.aspect_ratio, chart.force_aspect_ratio);
        Ok(play)
    }
}
fn add_file(hash: &mut Sha256, name: &str) -> Result<()> {
    let mut f = File::open(name).map_err(|_| "无法读取配套音频或噪域数据")?;
    let len = f.metadata().map_err(error)?.len();
    hash.update(len.to_le_bytes());
    if io::copy(&mut f, hash).map_err(error)? != len {
        return Err("文件已改变".into());
    }
    Ok(())
}
#[derive(Clone)]
pub(super) struct Media {
    pub local: Local,
    pub fingerprint: String,
    pub temporary: bool,
}
pub(super) struct Offer {
    pub pick: Pick,
    pub media: Media,
    pub file: Option<Arc<TempPath>>,
}
#[derive(Clone)]
pub(super) struct Cache {
    private: Arc<TempDir>,
    root: PathBuf,
}
impl Cache {
    pub fn new(root: &Path) -> Result<Self> {
        fs::create_dir_all(root).map_err(error)?;
        let private = tempfile::Builder::new()
            .prefix(".room-")
            .tempdir_in(root)
            .map_err(error)?;
        Ok(Self {
            private: Arc::new(private),
            root: root.into(),
        })
    }
    fn depot(&self, source: &Source) -> Result<Depot> {
        // Check untrusted protocol strings before using them as path components.
        let path = match source {
            Source::Server(key) | Source::Custom(key) | Source::Pack { hash: key, .. }
                if digest_ok(key) =>
            {
                self.private.path().join(key)
            }
            _ => return Err("无效的谱面存储位置".into()),
        };
        Ok(Depot::at(path))
    }
    pub fn fresh(&self) -> Result<Self> {
        Self::new(&self.root)
    }
    fn phira(&self, id: u32, hash: &str) -> Result<Depot> {
        if !digest_ok(hash) {
            return Err("Phira 谱面摘要错误".into());
        }
        Ok(Depot::at(
            self.root.join("phira").join(format!("{id}-{hash}")),
        ))
    }
    pub fn lookup(&self, pick: &Pick, candidates: Vec<Local>) -> Result<Option<Media>> {
        if !pick.valid() {
            return Err("房间谱面信息有误".into());
        }
        for local in candidates {
            if let Ok(fingerprint) = local.fingerprint()
                && fingerprint == pick.fingerprint
            {
                return Ok(Some(Media {
                    local,
                    fingerprint,
                    temporary: false,
                }));
            }
        }
        let depot = match &pick.source {
            Source::Local { .. } => return Err("本机缺少同版本的曲目、难度或分支".into()),
            Source::Phira(id) => self.phira(*id, &pick.fingerprint)?,
            source => self.depot(source)?,
        };
        for song in depot.songs() {
            if let Ok(m) = self.received(song, pick) {
                return Ok(Some(m));
            }
        }
        Ok(None)
    }
    fn received(&self, song: Song, pick: &Pick) -> Result<Media> {
        let mut media = checked(song, pick)?;
        let song = &mut media.local.song;
        match &pick.source {
            Source::Pack { chart, .. } => {
                // Pack transfers contain no artwork. Prefer the matching
                // installed cover in the UI, otherwise use a black background.
                song.cover.clear();
                song.blur.clear();
                song.thumb.clear();
                let c = &mut song.charts[0];
                c.source = if chart == "LY" {
                    "LY".into()
                } else {
                    "Pack".into()
                };
                c.difficulty = pick.difficulty.clone();
                c.level = pick.level;
                song.title = pick.title.clone();
                song.composer = pick.composer.clone();
            }
            Source::Server(key) | Source::Custom(key) if song.cover != "AllSong" => {
                // Cache only the decoded and re-encoded artwork, never the
                // archive or its manifest. The result screen can outlive play.
                if !digest_ok(key) {
                    return Err("曲绘摘要无效".into());
                }
                let dir = self.root.join("art").join(key);
                fs::create_dir_all(&dir).map_err(error)?;
                for (field, name) in [
                    (&mut song.cover, "cover.jpg"),
                    (&mut song.thumb, "thumb.jpg"),
                    (&mut song.blur, "blur.jpg"),
                ] {
                    let path = dir.join(name);
                    if !path.exists() {
                        let mut tmp = NamedTempFile::new_in(&dir).map_err(error)?;
                        io::copy(&mut File::open(&*field).map_err(error)?, tmp.as_file_mut())
                            .map_err(error)?;
                        if let Err(e) = tmp.persist_noclobber(&path)
                            && !path.exists()
                        {
                            return Err(error(e));
                        }
                    }
                    *field = path.to_string_lossy().replace('\\', "/");
                }
            }
            _ => {}
        }
        Ok(media)
    }
    pub fn offer(&self, local: Local) -> Result<Offer> {
        let (chart, _) = local.files()?;
        let song = &local.song;
        let fingerprint = local.fingerprint()?;
        let mut bytes = 0;
        let mut file = None;
        let source = match song.chapter.as_str() {
            phira::CHAPTER => {
                let id = song
                    .id
                    .strip_prefix("Phira.")
                    .and_then(|s| s.parse().ok())
                    .ok_or("无效的 Phira ID")?;
                Source::Phira(id)
            }
            data::CUSTOM => {
                let (mut f, n) = pack(&local, self.private.path())?;
                let mut hash = Sha256::new();
                io::copy(f.as_file_mut(), &mut hash).map_err(error)?;
                let key = format!("{:x}", hash.finalize());
                bytes = n;
                file = Some(Arc::new(f.into_temp_path()));
                Source::Custom(key)
            }
            _ => Source::Local {
                song: song.id.clone(),
                chart: song.charts[local.diff].key_name().into(),
                branch: local.branch.map(|i| i as u8),
            },
        };
        let pick = Pick {
            source,
            title: song.title.clone(),
            composer: song.composer.clone(),
            difficulty: chart.difficulty.clone(),
            level: chart.level,
            bytes,
            fingerprint: fingerprint.clone(),
        };
        if !pick.valid() {
            return Err("曲目信息或大小超出房间限制".into());
        }
        Ok(Offer {
            pick,
            media: Media {
                local,
                fingerprint,
                temporary: false,
            },
            file,
        })
    }
}
fn checked(mut song: Song, pick: &Pick) -> Result<Media> {
    if matches!(pick.source, Source::Server(_)) && song.composer.starts_with("OpPhilon   /   ") {
        song.cover = "AllSong".into();
        song.blur = "AllSongBlur".into();
        song.thumb = "AllSong".into();
    }
    let local = Local {
        song,
        diff: 0,
        branch: None,
        index: None,
    };
    let fingerprint = local.fingerprint()?;
    if !pick.fingerprint.is_empty() && fingerprint != pick.fingerprint {
        return Err("谱面或音频版本不同，请选曲人重新选定".into());
    }
    Ok(Media {
        local,
        fingerprint,
        temporary: !matches!(pick.source, Source::Phira(_)),
    })
}
fn pack(local: &Local, root: &Path) -> Result<(NamedTempFile, u64)> {
    let (chart, audio) = local.files()?;
    let song = &local.song;
    if song.chapter != data::CUSTOM || chart.source != data::CUSTOM {
        return Err("只能中转自定义谱面".into());
    }
    let base = Path::new(&chart.path).parent().ok_or("没有谱面目录")?;
    let ext = Path::new(audio)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "mp3" | "wav" | "m4a" | "ogg" | "flac" | "mp4" | "aac"
    ) {
        return Err("音频格式不支持".into());
    }
    let track = format!("track.{ext}");
    let name = if chart.format == "PEC" {
        "chart.pec"
    } else {
        "chart.json"
    };
    let info = serde_json::json!({
        "name":song.title,"composer":song.composer,"illustrator":song.illustrator,
        "level":chart.difficulty,"difficulty":chart.level,"charter":chart.charter,
        "chart":name,"music":track,"illustration":"cover.jpg",
        "previewStart":song.preview_start,"previewEnd":song.preview_end,
        "offset":chart.offset,"useRpe170Speed":chart.speed_170,
        "aspectRatio":chart.aspect_ratio,"forceAspectRatio":chart.force_aspect_ratio,
    });
    let mut out = NamedTempFile::new_in(root).map_err(error)?;
    let mut zip = ZipWriter::new(out.as_file_mut());
    let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("info.json", opt).map_err(error)?;
    zip.write_all(info.to_string().as_bytes()).map_err(error)?;
    let mut total = 0u64;
    // Construct both sides of this mapping here. Never include a directory,
    // a manifest, arbitrary ZIP names, player paths, saves or shader programs.
    for (remote, installed, required) in [
        (name, "chart.dat", true),
        (track.as_str(), track.as_str(), true),
        ("cover.jpg", "cover.jpg", true),
        ("thumb.jpg", "thumb.jpg", false),
        ("blockAreaList.json", "blockAreaList.json", false),
        ("extra.json", "extra.json", false),
    ] {
        let path = base.join(installed);
        if !required && !path.exists() {
            continue;
        }
        if path.is_symlink() || !path.is_file() {
            return Err(format!("配套文件无效  {installed}"));
        }
        let f = File::open(path).map_err(error)?;
        let size = f.metadata().map_err(error)?.len();
        if size == 0 || size > MAX_PACKAGE - total {
            return Err("分享包过大或文件为空".into());
        }
        total += size;
        zip.start_file(remote, opt).map_err(error)?;
        if io::copy(&mut f.take(size + 1), &mut zip).map_err(error)? != size {
            return Err("打包时文件已改变".into());
        }
    }
    zip.finish().map_err(error)?;
    let bytes = out.as_file().metadata().map_err(error)?.len();
    if bytes > MAX_PACKAGE {
        return Err("分享包不能超过 192 MiB".into());
    }
    out.as_file_mut().rewind().map_err(error)?;
    Ok((out, bytes))
}

fn http() -> Result<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|_| "无法建立房间文件连接".into())
}
fn remote(access: &Access, pick: &Pick, revision: u64, part: &str) -> Result<Response> {
    let (rev, key) = match &pick.source {
        Source::Server(hash) => (0, hash),
        Source::Custom(hash) | Source::Pack { hash, .. } => (revision, hash),
        _ => return Err("谱面不经过中转".into()),
    };
    if !digest_ok(key) {
        return Err("无效的文件摘要".into());
    }
    let address = format!(
        "{}/v1/charts/{}/{rev}/{key}/{part}",
        access.endpoint.http, access.code
    );
    let r = http()?
        .get(address)
        .bearer_auth(&access.token)
        .send()
        .map_err(|_| "无法连接谱面服务器")?;
    if !r.status().is_success() {
        return Err(format!("谱面已失效或不可用  HTTP {}", r.status().as_u16()));
    }
    Ok(r)
}
fn by_id(id: u32) -> Result<(phira::Client, phira::Entry)> {
    let api = phira::Client::new()?;
    let q = phira::Query {
        text: format!("#{id}"),
        page: 1,
        filter: 0,
    };
    let e = api
        .page(&q)?
        .results
        .into_iter()
        .find(|e| e.id == id)
        .ok_or("Phira 上未找到此谱面")?;
    Ok((api, e))
}
pub(super) fn preview(access: &Access, pick: &Pick, revision: u64) -> Result<::image::RgbaImage> {
    if let Source::Phira(id) = pick.source {
        let (api, e) = by_id(id)?;
        return api.art(&e, false);
    }
    let mut bytes = vec![];
    remote(access, pick, revision, "preview")?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(error)?;
    if bytes.len() > 1024 * 1024 {
        return Err("曲绘过大".into());
    }
    Ok(phira::picture(&bytes)?.thumbnail(1280, 800).to_rgba8())
}

pub(super) fn upload(access: &Access, id: u64, file: &Path) -> Result<()> {
    let address = format!("{}/v1/upload/{}/{id}", access.endpoint.http, access.code);
    let response = http()?
        .put(address)
        .bearer_auth(&access.token)
        .body(File::open(file).map_err(error)?)
        .send()
        .map_err(|_| "上传失败，请检查网络后重试")?;
    match response.status().as_u16() {
        201 => Ok(()),
        409 => Err("上传已取消或选曲人已变更".into()),
        422 => Err("服务器无法核对谱面包".into()),
        code => Err(format!("服务器拒绝了上传  HTTP {code}")),
    }
}

impl Cache {
    pub fn download(
        &self,
        access: &Access,
        pick: &Pick,
        revision: u64,
        mut tick: impl FnMut(Progress) -> bool,
    ) -> Result<Media> {
        if !pick.valid() {
            return Err("选曲信息无效".into());
        }
        let song = match &pick.source {
            Source::Phira(id) => {
                let (api, entry) = by_id(*id)?;
                let depot = self.phira(*id, &pick.fingerprint)?;
                // Validate an updated ID before publishing it as the pinned version.
                let work = tempfile::tempdir_in(self.private.path()).map_err(error)?;
                let song = api.install(&entry, &Depot::at(work.path()), &mut tick)?;
                checked(song, pick)?;
                if !tick(Progress::Preparing) {
                    return Err("已取消下载".into());
                }
                let dest = self
                    .root
                    .join("phira")
                    .join(format!("{id}-{}", pick.fingerprint));
                fs::create_dir_all(&dest).map_err(error)?;
                let path = dest.join(id.to_string());
                if !path.exists() {
                    crate::mobile::publish_dir(&work.path().join(id.to_string()), &path)
                        .map_err(error)?;
                }
                depot
                    .songs()
                    .into_iter()
                    .next()
                    .ok_or("未能载入 Phira 谱面")?
            }
            Source::Local { .. } => return Err("请安装相应的章节包".into()),
            Source::Server(key) | Source::Custom(key) | Source::Pack { hash: key, .. } => {
                let response = remote(access, pick, revision, "package")?;
                let mut temp = tempfile::Builder::new()
                    .suffix(".pez")
                    .tempfile_in(self.private.path())
                    .map_err(error)?;
                phira::transfer(response, temp.as_file_mut(), Some(pick.bytes), &mut tick)?;
                if !tick(Progress::Checking) {
                    return Err("已取消下载".into());
                }
                temp.as_file_mut().rewind().map_err(error)?;
                let mut hash = Sha256::new();
                io::copy(temp.as_file_mut(), &mut hash).map_err(error)?;
                if format!("{:x}", hash.finalize()) != *key {
                    return Err("下载的谱面包不完整，请重试".into());
                }
                if !tick(Progress::Preparing) {
                    return Err("已取消下载".into());
                }
                let depot = self.depot(&pick.source)?;
                if matches!(pick.source, Source::Pack { .. }) {
                    depot.import_room_pack(temp.path())?
                } else {
                    depot.import_chart(temp.path())?
                }
            }
        };
        self.received(song, pick)
    }
}
