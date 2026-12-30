//! Chapter overlay. The network worker only returns validated feed data.
use super::*;
use motion::Scroll;
use opphilon_announcements::{Feed, MAX_BYTES, PATH};
use std::{io::Read, sync::mpsc, time::Duration};
#[path = "announcements/markdown.rs"]
mod markdown;
use markdown::Document;

const PANEL: Plate = Plate::new(143., 66., 1314., 768.);
const ROW: f32 = 82.;
const LIST: f32 = 362.;
const BODY: f32 = 836.;
const DEFAULT_SERVER: &str = "http://222.186.150.10:19792";
pub(crate) const IMPORT_BLUE: Color = color_u8!(0, 119, 212, 255);

pub(crate) fn import_button(area: Rect, text: &str, size: f32) -> bool {
    let hover = area.contains(mouse());
    if hover {
        draw_rectangle(area.x, area.y, area.w, area.h, WHITE);
    }
    draw_rectangle_lines(area.x, area.y, area.w, area.h, 4., WHITE);
    middle(
        text,
        area.center().x,
        area.center().y,
        size,
        area.w - 24.,
        if hover { IMPORT_BLUE } else { WHITE },
    );
    activated(|v| area.contains(v))
}

fn endpoint() -> Result<reqwest::Url, &'static str> {
    let base = std::env::var("OPPHILON_ANNOUNCEMENTS_URL")
        .ok()
        .or_else(|| fs::read_to_string("save/announcements-url.txt").ok())
        .or_else(|| option_env!("OPPHILON_ANNOUNCEMENTS_URL").map(str::to_owned))
        .unwrap_or_else(|| DEFAULT_SERVER.to_owned());
    feed_url(&base)
}

fn feed_url(base: &str) -> Result<reqwest::Url, &'static str> {
    let mut url = reqwest::Url::parse(base.trim()).map_err(|_| "公告地址无效")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("公告地址无效");
    }
    let mut path = url.path().trim_end_matches('/').to_owned();
    if !path.ends_with(PATH) {
        path.push_str(PATH);
    }
    url.set_path(&path);
    Ok(url)
}

#[cfg(test)]
#[test]
fn announcement_address_accepts_server_or_full_endpoint() {
    let expected = "http://222.186.150.10:19792/v1/announcements";
    for input in [
        DEFAULT_SERVER,
        expected,
        "http://222.186.150.10:19792/v1/announcements/",
    ] {
        assert_eq!(feed_url(input).unwrap().as_str(), expected);
    }
}

fn fetch() -> Result<Feed, &'static str> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(6))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "无法初始化公告服务")?;
    let response = client
        .get(endpoint()?)
        .send()
        .map_err(|_| "暂时无法连接公告服务")?;
    if !response.status().is_success() {
        return Err("公告服务暂不可用");
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "公告下载中断")?;
    Feed::parse(&bytes)
}

#[derive(Default)]
pub(crate) struct Board {
    open: bool,
    progress: f32,
    feed: Feed,
    selected: Option<usize>,
    document: Document,
    document_width: f32,
    list: Scroll,
    body: Scroll,
    task: Option<mpsc::Receiver<Result<Feed, &'static str>>>,
    error: Option<&'static str>,
}

#[derive(Clone, Copy)]
enum Region {
    Chapter(Plate),
    Import(Rect),
}

impl Region {
    fn bounds(self) -> Rect {
        match self {
            Self::Chapter(p) => Rect::new(p.x, p.y, p.w, p.h),
            Self::Import(r) => r,
        }
    }
    fn left(self, y: f32) -> f32 {
        match self {
            Self::Chapter(p) => p.left(y),
            Self::Import(r) => r.x,
        }
    }
    fn contains(self, point: Vec2) -> bool {
        match self {
            Self::Chapter(p) => p.contains(point),
            Self::Import(r) => r.contains(point),
        }
    }
    fn row(self, y: f32, height: f32, offset: f32, width: f32, color: Color) {
        let x = self.left(y + height * 0.5) + offset;
        let skew = if matches!(self, Self::Chapter(_)) {
            slant(height)
        } else {
            0.
        };
        quad(x, y, width, height, skew, color);
    }
}

fn scroll(scroll: &mut Scroll, region: Region, height: f32, active: bool) {
    let area = region.bounds();
    let limit = (height - area.h).max(0.);
    let dt = get_frame_time();
    if active && pressed() && region.contains(pointer_start()) {
        scroll.start();
    }
    if scroll.tracking {
        scroll.drag(-drag().y, dt, limit);
        if !active || !down() || released() {
            scroll.release(limit, 0.26, 0.);
        }
    }
    if active && region.contains(mouse()) {
        let delta = step();
        if delta != 0 {
            scroll.to((scroll.target() + delta as f32 * 100.).clamp(0., limit));
        }
        if key(KeyCode::Home) {
            scroll.to(0.);
        }
        if key(KeyCode::End) {
            scroll.to(limit);
        }
    }
    scroll.tick(dt);
    if limit > 0. {
        let h = (area.h * area.h / height).max(32.);
        let y = area.y + (area.h - h) * (scroll.pos / limit).clamp(0., 1.);
        region.row(y, h, area.w - 4., 4., a(WHITE, 0.6));
    }
}

impl Board {
    pub(crate) fn open_import(&mut self) {
        self.open = true;
        self.refresh();
        cancel_pointer();
    }

    pub(crate) fn import_screen(&mut self) {
        self.update();
        clear_background(IMPORT_BLUE);
        let bounds = bounds();
        let width = (bounds.w * 0.84).min(1450.);
        let x = bounds.center().x - width * 0.5;
        let y = bounds.y + (bounds.h * 0.09).min(110.);
        let bottom = bounds.bottom() - (bounds.h * 0.08).min(100.);
        let right = x + width;
        let back = Rect::new(right - 234., y, 234., 70.);
        let refresh = Rect::new(back.x - 167., y, 145., 70.);
        label("公告列表", x, y + 34., 44., WHITE);
        if escape() || import_button(back, "返回资源导入", 26.) {
            self.open = false;
            self.list.teleport(self.list.pos);
            self.body.teleport(self.body.pos);
            cancel_pointer();
            return;
        }
        if import_button(refresh, "刷新", 26.) {
            self.refresh();
        }
        let status = if self.task.is_some() {
            "正在读取公告…"
        } else {
            self.error.unwrap_or("")
        };
        let status_y = if refresh.x - x < 650. {
            y + 103.
        } else {
            y + 36.
        };
        let status_x = if status_y > y + 70. { x } else { x + 247. };
        let status_w = if status_y > y + 70. {
            width
        } else {
            refresh.x - status_x - 12.
        };
        fit(status, status_x, status_y, 24., status_w, WHITE);
        let top = if status_y > y + 70. {
            y + 142.
        } else {
            y + 100.
        };
        draw_line(x, top, right, top, 2., WHITE);
        if self.feed.items.is_empty() {
            if self.task.is_none() {
                label(
                    if self.error.is_some() {
                        "点击刷新重试"
                    } else {
                        "暂无公告"
                    },
                    x,
                    top + 64.,
                    29.,
                    WHITE,
                );
            }
            return;
        }
        let top = top + 28.;
        let stacked = width < 1060. || bounds.h > bounds.w;
        let (list, detail) = if stacked {
            let h = (self.feed.items.len() as f32 * ROW).min(ROW * 3.);
            (
                Rect::new(x, top, width, h),
                Rect::new(x, top + h + 34., width, bottom - top - h - 34.),
            )
        } else {
            let w = (width * 0.31).min(424.);
            draw_line(x + w + 20., top, x + w + 20., bottom, 2., a(WHITE, 0.6));
            (
                Rect::new(x, top, w, bottom - top),
                Rect::new(x + w + 52., top, width - w - 52., bottom - top),
            )
        };
        if let Some(Action::Select(i)) = self.list_rows(Region::Import(list), true) {
            self.select(Some(i));
            cancel_pointer();
        }
        let Some(index) = self.selected else {
            return;
        };
        let item = &self.feed.items[index];
        trimmed(
            &item.title,
            detail.x,
            detail.y + 24.,
            34.,
            detail.w - 10.,
            WHITE,
        );
        label(&item.date, detail.x, detail.y + 66., 21., a(WHITE, 0.85));
        let body = Rect::new(detail.x, detail.y + 101., detail.w, detail.h - 101.);
        if let Some(Action::Link(url)) = self.body_text(Region::Import(body), true) {
            if !open_link(url) {
                self.error = Some("无法打开浏览器");
            }
            cancel_pointer();
        }
    }
    pub(super) fn ready(&self) -> bool {
        self.open && self.progress >= 1.
    }
    pub(crate) fn visible(&self) -> bool {
        self.open || self.progress > 0.
    }

    fn refresh(&mut self) {
        if self.task.is_some() {
            return;
        }
        self.error = None;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(fetch());
        });
        self.task = Some(rx);
    }

    fn select(&mut self, index: Option<usize>) {
        self.selected = index;
        self.body.teleport(0.);
        self.document_width = 0.;
        self.document = Document::default();
    }

    fn update(&mut self) {
        let Some(task) = &self.task else {
            return;
        };
        let result = match task.try_recv() {
            Ok(value) => value,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("公告读取中断"),
        };
        self.task = None;
        match result {
            Err(error) => self.error = Some(error),
            Ok(feed) => {
                let old = self.selected.map(|i| &self.feed.items[i]);
                let index = old
                    .and_then(|item| feed.items.iter().position(|v| v.id == item.id))
                    .or_else(|| (!feed.items.is_empty()).then_some(0));
                let unchanged = old.zip(index).is_some_and(|(item, i)| {
                    item.id == feed.items[i].id && item.markdown == feed.items[i].markdown
                });
                self.feed = feed;
                if !unchanged {
                    self.select(index);
                } else {
                    self.selected = index;
                }
                self.list.teleport(
                    (index.unwrap_or(0) as f32 * ROW)
                        .min((self.feed.items.len() as f32 * ROW - 640.).max(0.)),
                );
            }
        }
    }

    fn draw(&mut self, active: bool) -> Option<Action> {
        let p = PANEL;
        p.shadow(24., 0.63);
        p.fill(color_u8!(17, 23, 32, 252));
        let head = p.row(p.y, 86.);
        head.fill(a(WHITE, 0.07));
        head.col(0., 7.).fill(CYAN_LIGHT);
        label("公告列表", head.x + 38., head.cy(), 34., WHITE);
        let status = if self.task.is_some() {
            "正在刷新…"
        } else {
            self.error.unwrap_or("")
        };
        trimmed(
            status,
            head.x + 265.,
            head.cy(),
            21.,
            610.,
            if self.error.is_some() { SUN } else { GRAY },
        );
        let refresh = head.col(p.w - 320., 158.);
        let close = head.col(p.w - 160., 160.);
        for (button, caption) in [(refresh, "刷新"), (close, "关闭")] {
            let lit = active && button.hover();
            button.fill(if lit { WHITE } else { a(WHITE, 0.08) });
            button.caption(caption, 24., if lit { INK } else { WHITE });
        }
        if active && (escape() || close.clicked()) {
            return Some(Action::Close);
        }
        if active && refresh.clicked() {
            return Some(Action::Refresh);
        }
        if self.feed.items.is_empty() {
            let message = if self.task.is_some() {
                "正在读取公告…"
            } else if self.error.is_some() {
                "点击刷新重试"
            } else {
                "暂无公告"
            };
            center(message, p.cx(), p.cy(), 27., a(WHITE, 0.75));
            return None;
        }
        let list = p.row(p.y + 108., 640.).col(18., LIST);
        list.fill(a(BLACK, 0.28));
        if let Some(action) = self.list_rows(Region::Chapter(list), active) {
            return Some(action);
        }
        let item = &self.feed.items[self.selected?];
        let header = p.row(p.y + 112., 88.).col(417., BODY);
        trimmed(
            &item.title,
            header.left(header.y + 24.),
            header.y + 24.,
            33.,
            BODY,
            WHITE,
        );
        label(
            &item.date,
            header.left(header.y + 62.),
            header.y + 62.,
            20.,
            a(WHITE, 0.58),
        );
        header
            .row(header.y + header.h - 1., 1.)
            .fill(a(WHITE, 0.14));
        let body = p.row(p.y + 224., 521.).col(417., BODY);
        self.body_text(Region::Chapter(body), active)
    }

    fn list_rows(&mut self, region: Region, active: bool) -> Option<Action> {
        let list = region.bounds();
        let flat = matches!(region, Region::Import(_));
        scroll(
            &mut self.list,
            region,
            ROW * self.feed.items.len() as f32,
            active,
        );
        let mut choice = None;
        clip_rows(list.y, list.y + list.h, || {
            for (i, item) in self.feed.items.iter().enumerate() {
                let y = list.y + i as f32 * ROW - self.list.pos;
                if y + ROW < list.y || y > list.y + list.h {
                    continue;
                }
                let width = list.w - 8.;
                let current = self.selected == Some(i);
                let hover = region.contains(mouse()) && (y..y + ROW - 2.).contains(&mouse().y);
                region.row(
                    y,
                    ROW - 2.,
                    0.,
                    width,
                    if current {
                        WHITE
                    } else {
                        a(WHITE, if hover { 0.13 } else { 0.04 })
                    },
                );
                if current && !flat {
                    region.row(y, ROW - 2., 0., 6., CYAN_LIGHT);
                }
                let color = if current {
                    if flat { IMPORT_BLUE } else { INK }
                } else {
                    WHITE
                };
                trimmed(
                    &item.title,
                    region.left(y + 26.) + 21.,
                    y + 26.,
                    24.,
                    width - 44.,
                    color,
                );
                label(
                    &item.date,
                    region.left(y + 58.) + 21.,
                    y + 58.,
                    18.,
                    a(color, 0.63),
                );
                if active
                    && activated(|v| {
                        region.contains(v)
                            && (y..y + ROW - 2.).contains(&v.y)
                            && v.x < region.left(v.y) + width
                    })
                {
                    choice = Some(i);
                }
            }
        });
        choice.map(Action::Select)
    }

    fn body_text(&mut self, body: Region, active: bool) -> Option<Action> {
        let width = body.bounds().w;
        if self.document_width != width {
            self.document =
                Document::layout(&self.feed.items[self.selected?].markdown, width - 12.);
            self.document_width = width;
        }
        scroll(&mut self.body, body, self.document.height, active);
        self.document
            .draw(body, self.body.pos, active)
            .map(Action::Link)
    }
}

enum Action {
    Close,
    Refresh,
    Select(usize),
    Link(std::sync::Arc<str>),
}

pub(super) fn open_link(url: std::sync::Arc<str>) -> bool {
    #[cfg(target_os = "ios")]
    {
        dispatch2::DispatchQueue::main().exec_async(move || {
            let _ = webbrowser::open(&url);
        });
        true
    }
    #[cfg(not(target_os = "ios"))]
    {
        webbrowser::open(&url).is_ok()
    }
}

impl App {
    pub(super) fn announcement_button(&mut self) {
        let p = Plate::top(-22., bottom() - 101., 355., 82.);
        p.fill(a(BLACK, if p.hover() { 0.9 } else { 0.72 }));
        p.col(p.w - 7., 7.).fill(CYAN_LIGHT);
        let icon = p.col(69., 38.);
        for i in 0..3 {
            let bar = icon.row(icon.cy() - 16. + 14. * i as f32, 4.);
            bar.col(0., if i == 2 { 22. } else { 36. }).fill(WHITE);
        }
        label("公告列表", p.x + 142., p.cy(), 29., WHITE);
        if p.clicked() {
            self.board.open = true;
            if !self.temporary {
                self.board.refresh();
            }
            self.sound("Tap1");
            cancel_pointer();
        }
    }

    pub(super) fn announcement_panel(&mut self) {
        self.board.update();
        let dt = get_frame_time().min(0.08);
        let step = if self.board.open {
            dt / 0.26
        } else {
            -dt / 0.18
        };
        let t = (self.board.progress + step).clamp(0., 1.);
        self.board.progress = t;
        let active = self.board.ready();
        full_rect(a(BLACK, 0.6 * smooth(t)));
        let scale = 0.78 + 0.22 * (0.65 * smooth(t) + 0.35 * ease(t));
        let action = panel_zoom(scale, || {
            with_alpha(smooth(t * 1.75), || self.board.draw(active))
        });
        match action {
            Some(Action::Close) => {
                self.board.open = false;
                self.sound("Tap2");
            }
            Some(Action::Refresh) => {
                self.board.refresh();
                self.sound("Tap1");
            }
            Some(Action::Select(i)) => {
                self.board.select(Some(i));
                self.sound("Tap1");
            }
            Some(Action::Link(url)) => {
                self.sound("Tap1");
                if !open_link(url) {
                    self.notice("无法打开浏览器");
                }
            }
            None => return,
        }
        cancel_pointer();
    }
}
