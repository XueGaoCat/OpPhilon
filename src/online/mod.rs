//! Friend rooms use the existing stage, selector and local judgment engine.
mod chat;
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
mod check;
mod game;
mod media;
mod picker;
mod sync;
#[cfg(all(
    test,
    any(target_os = "windows", target_os = "linux", target_os = "macos")
))]
mod tests;
mod transport;
mod views;

use super::*;
use media::{Cache, Local, Media, Offer};
use opphilon_room::{
    Action, Id, Member, Mode, PORT, PROTOCOL, Phase, Pick, QqContact, Request, Room, Score, Source, Status,
};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc::{self, Receiver},
    },
    time::Instant,
};
use transport::{Access, Endpoint, Event as WireEvent, Link};

const BETA_SERVER: &str = "http://222.186.150.10:19790/";

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Screen {
    #[default]
    Home,
    Room,
    Server,
    Scores,
}
#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Panel {
    #[default]
    None,
    Leave,
    Control,
    Share,
    Member(Id),
    Suggestion,
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    EndServer,
    InsecureHttp,
    Chat,
}

struct Job<T> {
    rx: Receiver<Result<T, String>>,
    progress: Arc<AtomicU8>,
}
impl<T: Send + 'static> Job<T> {
    fn start(work: impl FnOnce(&AtomicU8) -> Result<T, String> + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let progress = Arc::new(AtomicU8::new(0));
        let p = progress.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work(&p));
        });
        Self { rx, progress }
    }
    fn poll(job: &mut Option<Self>) -> Option<Result<T, String>> {
        let result = match job.as_ref()?.rx.try_recv() {
            Ok(value) => value,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err("后台任务中止，请重试".into()),
        };
        *job = None;
        Some(result)
    }
}
impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.progress.store(255, Ordering::Relaxed);
    }
}
enum Work {
    Locate(Option<Media>),
    Receive(Media),
    Prepare(Box<Play>),
    Offer(Box<Offer>),
    Sent,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Task {
    Locate,
    Receive,
    Prepare,
    Offer,
    Send,
}
#[derive(Default)]
struct Art {
    source: Option<Source>,
    task: Option<Job<::image::RgbaImage>>,
    tex: Option<Texture2D>,
}
impl Art {
    fn request(&mut self, access: &Access, pick: &Pick, revision: u64) {
        if matches!(pick.source, Source::Pack { .. } | Source::Local { .. }) {
            return;
        }
        if self.source.as_ref() == Some(&pick.source) {
            return;
        }
        let access = access.clone();
        let pick = pick.clone();
        self.tex = None;
        self.source = Some(pick.source.clone());
        self.task = Some(Job::start(move |_| {
            media::preview(&access, &pick, revision)
        }));
    }
    fn poll(&mut self) {
        if let Some(Ok(img)) = Job::poll(&mut self.task) {
            let t = Texture2D::from_rgba8(img.width() as u16, img.height() as u16, &img);
            t.set_filter(FilterMode::Linear);
            self.tex = Some(t);
        }
    }
}
#[derive(Default)]
struct Browser {
    index: usize,
    order: usize,
    reverse: bool,
    scroll: motion::Scroll,
    axis: Option<motion::Axis>,
    search: search::Search,
    art: Art,
    focus: Option<usize>,
    since: f64,
    groups: Vec<picker::SongGroup>,
    visible: Vec<usize>,
    difficulty: String,
    badge: motion::Scroll,
    branch: Option<u8>,
    dirty: bool,
}
#[derive(Default)]
struct Session {
    chat: chat::Chat,
    popup: views::Popup,
    pairing: Option<(String, Option<String>, Instant, Option<QqContact>)>,
    link: Option<Link>,
    access: Option<Access>,
    cache: Option<Cache>,
    me: Id,
    room: Room,
    catalog: Vec<Pick>,
    clock: Option<(Instant, u64)>,
    rtt: u64,
    retry: bool,
    screen: Screen,
    panel: Panel,
    hide_code: bool,
    replay_after_download: bool,
    browser: Browser,
    rows: HashMap<Id, motion::Scroll>,
    art: Art,
    media: Option<Media>,
    last_art: Option<(String, String)>,
    job: Option<Job<Work>>,
    task: Option<Task>,
    last_progress: u8,
    problem: Option<String>,
    offer: Option<Offer>,
    ticket: Option<u64>,
    prepared: Option<Stage>,
    played: u64,
    start_cue: Option<Instant>,
    pending: Option<(u64, Action)>,
    last_update: f64,
    exit_until: f64,
    library: Option<Library>,
    per_tab: HashMap<usize, Library>,
    automatic: bool,
    mirror: bool,
    score_order: usize,
    score_reverse: bool,
    member_order: usize,
    member_reverse: bool,
}
impl Session {
    fn starts_round(&self, next: &Room) -> bool {
        self.connected()
            && self.room.code == next.code
            && next.round > self.room.round
            && matches!(next.phase, Phase::Playing { .. })
    }

    fn send(&self, a: Action) {
        if let Some(link) = &self.link {
            link.act(&self.room, a);
        }
    }
    fn connected(&self) -> bool {
        self.me != 0
    }
    fn member(&self) -> Option<&Member> {
        self.room.member(self.me)
    }
    fn host(&self) -> bool {
        self.me == self.room.host
    }
    fn picker(&self) -> bool {
        self.me == self.room.picker
    }
    fn server_ms(&self) -> u64 {
        self.clock.map_or(0, |(base, ms)| {
            ms.saturating_add(base.elapsed().as_millis() as u64)
        })
    }
    fn busy(
        &mut self,
        task: Task,
        work: impl FnOnce(&AtomicU8) -> Result<Work, String> + Send + 'static,
    ) {
        self.task = Some(task);
        self.problem = None;
        self.job = Some(Job::start(work));
        self.last_progress = 0;
    }
    fn cancel(&mut self) {
        self.task = None;
        self.job = None;
        self.problem = None;
    }
    fn discard_files(&mut self) {
        self.replay_after_download = false;
        self.media = None;
        // Every job holds a clone of its own cache. A cancelled writer
        // therefore can't publish into the next selection's directory.
        if let Some(old) = self.cache.take() {
            match old.fresh() {
                Ok(fresh) => self.cache = Some(fresh),
                Err(e) => self.problem = Some(e),
            }
        }
    }
    fn played_files(&mut self) {
        if let Some(media) = &self.media {
            let v = &media.local;
            if !v.song.art(v.diff).is_empty() {
                self.last_art = Some((v.song.art(v.diff).into(), v.song.backdrop(v.diff).into()));
            }
        }
        // Room updates may already refer to the next song when the last
        // player leaves the stage. Use the origin of the actual files.
        if self.media.as_ref().is_some_and(|m| m.temporary) {
            self.discard_files();
        }
    }
    fn progress(&self) -> u8 {
        self.job.as_ref().map_or(self.last_progress, |j| {
            j.progress.load(Ordering::Relaxed).min(100)
        })
    }
    fn ready(&self) -> bool {
        self.member().is_some_and(|m| m.status == Status::Ready)
    }
    fn rest(&self) -> bool {
        self.member().is_some_and(|m| m.status == Status::Rest)
    }
}

#[derive(Default)]
pub(super) struct Multiplayer {
    account: Option<(String, String, String)>,
    session: Session,
    address: search::Search,
    code: search::Search,
    create: bool,
    mode: Mode,
    initialized: bool,
    /// In-game opponent strip: 0 rank + gap, 1 rank only, 2 hidden.
    hud_mode: u8,
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    host: Option<opphilon_room::server::Running>,
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    hosting: Option<Job<opphilon_room::server::Running>>,
    local_addr: String,
}
impl Multiplayer {
    pub(super) fn active(&self) -> bool {
        self.session.connected()
    }
    pub(super) fn library(&self) -> Option<&Library> {
        self.session.library.as_ref()
    }
}

impl App {
    pub(super) fn open_multiplayer(&mut self) {
        if !self.multi.initialized {
            self.multi.initialized = true;
            self.multi.create = true;
            self.multi.address.text = std::env::var("OPPHILON_SERVER")
                .ok()
                .or_else(|| fs::read_to_string("save/room-server.txt").ok())
                .filter(|s| Endpoint::parse(s).is_ok())
                .unwrap_or_else(|| format!("127.0.0.1:{PORT}"));
        }
        self.sound("Tap1");
        self.go(Online);
    }
    fn connect_room(&mut self) -> Result<(), String> {
        let h = &mut self.multi;
        if h.session.link.is_some() {
            return Ok(());
        }
        let endpoint = Endpoint::parse(&h.address.text)?;
        let code = if h.create && h.code.text.trim().is_empty() {
            String::new()
        } else {
            opphilon_room::room_code(&h.code.text)?
        };
        let login = h
            .account
            .as_ref()
            .filter(|(server, _, _)| server == &endpoint.http)
            .map(|(_, _, token)| token.clone());
        let enter = Request::Enter {
            version: PROTOCOL,
            code,
            login,
            create: h.create.then_some(h.mode),
            name: self.cfg.name.clone(),
            avatar: self.cfg.avatar as u32,
        };
        let cache = Cache::new(Path::new("save/room-cache"))?;
        let link = Link::open(endpoint, enter)?;
        h.session = Session {
            link: Some(link),
            cache: Some(cache),
            mirror: self.cfg.mirror,
            ..Default::default()
        };
        Ok(())
    }
    fn close_room(&mut self) {
        self.multi.session.chat.input.finish_editing();
        self.multi.session.browser.search.finish_editing();
        self.audio.stop();
        if let Some(mut old) = self.multi.session.library.take() {
            old.refresh_stats(&self.db, &self.cfg);
            self.lib = old;
        }
        self.multi.session = Session::default();
        self.stage = Stage::default();
        self.go(Online);
    }
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    fn local_host(&mut self) {
        if self.multi.hosting.is_some() {
            return;
        }
        self.multi.hosting = Some(Job::start(|_| {
            opphilon_room::server::Server::bind(
                ([0, 0, 0, 0], PORT).into(),
                Path::new("RoomCharts"),
            )
            .and_then(|s| s.background())
            .map_err(|e| format!("开服失败  {e}"))
        }));
    }
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    fn poll_host(&mut self) {
        match Job::poll(&mut self.multi.hosting) {
            Some(Ok(server)) => {
                use std::net::UdpSocket;
                let ip = UdpSocket::bind("0.0.0.0:0")
                    .and_then(|s| {
                        s.connect("192.168.0.1:9")?;
                        s.local_addr()
                    })
                    .map(|a| a.ip().to_string())
                    .unwrap_or_default();
                self.multi.local_addr = if ip.is_empty() {
                    "".into()
                } else {
                    format!("{ip}:{PORT}")
                };
                self.multi.host = Some(server);
                self.multi.address.text = format!("127.0.0.1:{PORT}");
                self.multi.create = true;
                self.notice("本机服务已启动，可以创建房间");
            }
            Some(Err(e)) => self.notice(e),
            None => {}
        }
    }
}
