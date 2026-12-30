use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use opphilon_announcements::{Announcement, DEFAULT_PORT, Feed, MAX_BYTES, PATH};
use serde::Deserialize;
use std::{
    env, fs,
    io::{self, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tokio::net::TcpListener;

type Shared = Arc<Mutex<Store>>;
struct Store {
    path: PathBuf,
    feed: Feed,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
enum Change {
    Publish {
        id: Option<u64>,
        title: String,
        markdown: String,
    },
    Withdraw {
        id: u64,
    },
}

#[derive(Deserialize)]
struct Edit {
    revision: u64,
    #[serde(flatten)]
    change: Change,
}

impl Store {
    fn load(path: PathBuf) -> io::Result<Self> {
        let feed = match fs::read(&path) {
            Ok(bytes) => Feed::parse(&bytes).map_err(io::Error::other)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Feed::default(),
            Err(e) => return Err(e),
        };
        Ok(Self { path, feed })
    }

    fn apply(&mut self, edit: Edit) -> Result<(), (StatusCode, &'static str)> {
        if edit.revision != self.feed.revision {
            return Err((StatusCode::CONFLICT, "公告已有更新，请刷新管理页后重试"));
        }
        let mut next = self.feed.clone();
        next.revision = next
            .revision
            .checked_add(1)
            .ok_or((StatusCode::CONFLICT, "版本号已达到上限"))?;
        match edit.change {
            Change::Publish {
                id,
                title,
                markdown,
            } => {
                let title = title.trim().to_owned();
                if let Some(id) = id {
                    let item = next
                        .items
                        .iter_mut()
                        .find(|item| item.id == id)
                        .ok_or((StatusCode::NOT_FOUND, "公告已撤回"))?;
                    item.title = title;
                    item.markdown = markdown;
                } else {
                    let date = time::OffsetDateTime::now_utc()
                        .to_offset(time::UtcOffset::from_hms(8, 0, 0).unwrap())
                        .date();
                    next.items.insert(
                        0,
                        Announcement {
                            id: next.revision,
                            date: date.to_string(),
                            title,
                            markdown,
                        },
                    );
                }
            }
            Change::Withdraw { id } => {
                let index = next
                    .items
                    .iter()
                    .position(|item| item.id == id)
                    .ok_or((StatusCode::NOT_FOUND, "公告已撤回"))?;
                next.items.remove(index);
            }
        }
        next.validate()
            .map_err(|msg| (StatusCode::BAD_REQUEST, msg))?;
        let bytes = serde_json::to_vec(&next)
            .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "公告编码失败"))?;
        if bytes.len() > MAX_BYTES {
            return Err((StatusCode::BAD_REQUEST, "公告列表过大，请撤回部分旧公告"));
        }
        save(&self.path, &bytes).map_err(|e| {
            eprintln!("公告保存失败  {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "保存失败，请检查数据目录",
            )
        })?;
        self.feed = next;
        Ok(())
    }
}

fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // Keep the temporary file on the data volume. A normal file avoids
    // Windows' extra attribute changes when persisting a temporary handle.
    let temp = path.with_extension(format!("{:016x}.tmp", rand::random::<u64>()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e|io::Error::new(e.kind(),format!("无法在 {} 创建文件  {e}",path.display())))?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| fs::rename(&temp, path).map_err(|e|
        io::Error::new(e.kind(),format!("无法替换 {}  {e}",path.display()))));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

async fn feed(State(store): State<Shared>) -> Response {
    let store = store.lock().unwrap_or_else(|p| p.into_inner());
    ([(header::CACHE_CONTROL, "no-store")], Json(&store.feed)).into_response()
}

async fn edit(State(store): State<Shared>, Json(edit): Json<Edit>) -> Response {
    let mut store = store.lock().unwrap_or_else(|p| p.into_inner());
    match store.apply(edit) {
        Ok(()) => Json(&store.feed).into_response(),
        Err(error) => error.into_response(),
    }
}

async fn manager() -> impl IntoResponse {
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; connect-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'",
            ),
        ],
        Html(include_str!("manager.html")),
    )
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let mut bind = SocketAddr::from(([0, 0, 0, 0], DEFAULT_PORT));
    let mut path = env::current_exe()?.with_file_name("announcements.json");
    let mut open = true;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bind" => {
                bind = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or_else(|| io::Error::other("请指定监听地址，例如 127.0.0.1:19792"))?
            }
            "--data" => {
                path = env::current_dir()?.join(
                    args.next()
                        .ok_or_else(|| io::Error::other("请指定公告数据文件"))?,
                )
            }
            "--no-open" => open = false,
            "--help" | "-h" => {
                println!(
                    "OpPhilon 公告服务\n  --bind <IP:端口>  公告接口监听地址，默认 0.0.0.0:{DEFAULT_PORT}\n  --data <文件>  公告数据，默认 EXE 同目录 announcements.json\n  --no-open  启动时只显示管理地址"
                );
                return Ok(());
            }
            _ => return Err(io::Error::other("未知参数，请使用 --help 查看用法")),
        }
    }
    let store = Arc::new(Mutex::new(Store::load(path.clone())?));
    let public = TcpListener::bind(bind).await?;
    let local = TcpListener::bind("127.0.0.1:0").await?;
    let token = format!("{:032x}", rand::random::<u128>());
    let url = format!(
        "http://{local_addr}/{token}/",
        local_addr = local.local_addr()?
    );
    let api = Router::new()
        .route(PATH, get(feed))
        .with_state(store.clone());
    let admin = Router::new()
        .route(&format!("/{token}/"), get(manager))
        .route(&format!("/{token}/data"), get(feed).post(edit))
        .layer(DefaultBodyLimit::max(128 * 1024))
        .with_state(store);
    println!(
        "OpPhilon 公告服务\n公告监听  {}\n公告路径  {PATH}\n数据文件  {}\n本机管理  {url}\n关闭窗口即可停止服务",
        public.local_addr()?,
        path.display()
    );
    if open && webbrowser::open(&url).is_err() {
        eprintln!("请在浏览器中打开上面的本机管理地址");
    }
    tokio::select! {
        result = axum::serve(public, api) => result,
        result = axum::serve(local, admin) => result,
    }
}
