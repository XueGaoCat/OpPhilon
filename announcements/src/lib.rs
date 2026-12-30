//! Shared, bounded wire format for the announcement feed.
use serde::{Deserialize, Serialize};

pub const PATH: &str = "/v1/announcements";
pub const DEFAULT_PORT: u16 = 19792;
pub const MAX_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_ITEMS: usize = 100;
pub const MAX_MARKDOWN: usize = 16 * 1024;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Feed {
    pub revision: u64,
    pub items: Vec<Announcement>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Announcement {
    pub id: u64,
    pub date: String,
    pub title: String,
    pub markdown: String,
}

impl Feed {
    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() > MAX_BYTES {
            return Err("公告列表过大");
        }
        let feed: Self = serde_json::from_slice(bytes).map_err(|_| "公告格式错误")?;
        feed.validate()?;
        Ok(feed)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.items.len() > MAX_ITEMS {
            return Err("最多发布 100 条公告，请先撤回旧公告");
        }
        let mut ids = std::collections::HashSet::new();
        for item in &self.items {
            if item.id == 0
                || !ids.insert(item.id)
                || item.date.len() != 10
                || !item.date.bytes().all(|c| c.is_ascii_digit() || c == b'-')
            {
                return Err("公告编号或日期无效");
            }
            if item.title.trim().is_empty()
                || item.title.chars().count() > 80
                || item.title.chars().any(char::is_control)
            {
                return Err("标题需为 1 至 80 个字符，且不能换行");
            }
            if item.markdown.trim().is_empty() || item.markdown.len() > MAX_MARKDOWN {
                return Err("正文不能为空，最多 16 KiB");
            }
        }
        Ok(())
    }
}
