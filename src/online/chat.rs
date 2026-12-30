//! Per-room UI state. Keep server identity and body separate from rendering.
//! Offset is measured from the end, so the list can stay on the same lines
//! when a new entry arrives while the player is reading older messages.
use super::*;
use opphilon_room::{HISTORY_LIMIT, LogEntry, LogKind};
use std::collections::VecDeque;

pub(super) const LINE: f32 = 32.;
pub(super) const TEXT_SIZE: f32 = 21.;
pub(super) const TEXT_WIDTH: f32 = 660.;
pub(super) struct Message {
    pub entry: LogEntry,
    pub lines: Vec<String>,
}
impl Message {
    pub fn height(&self) -> f32 {
        LINE * self.lines.len().max(1) as f32 + 16.
    }
}

#[derive(Default)]
pub(super) struct Chat {
    pub messages: VecDeque<Message>,
    pub unread: usize,
    pub input: search::Search,
    pub moderated: bool,
    pub scroll: motion::Scroll,
    pending: Option<String>,
}
fn wrap(text: &str, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut current = String::new();
        for ch in paragraph.chars().filter(|&c| opphilon_room::printable(c)) {
            current.push(ch);
            if measure(&current) > TEXT_WIDTH {
                current.pop();
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                current.push(ch);
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    lines
}
impl Chat {
    pub fn receive(&mut self, entries: Vec<LogEntry>, me: Id, initial: bool) {
        for entry in entries.into_iter().rev().take(HISTORY_LIMIT).rev() {
            if self
                .messages
                .back()
                .is_some_and(|m| m.entry.seq >= entry.seq)
                || entry.text.len() > 2048
            {
                continue;
            }
            let mine = matches!(&entry.kind,LogKind::Chat{from,..} if *from==me);
            if mine && self.pending.as_deref() == Some(&entry.text) {
                self.pending = None;
                self.input.clear();
                self.scroll.teleport(0.);
            }
            let lines = wrap(&entry.text, |s| text_width(s, TEXT_SIZE));
            let message = Message { entry, lines };
            if message.lines.is_empty() {
                continue;
            }
            if self.scroll.pos > 1. || self.scroll.target() > 1. {
                self.scroll.shift(message.height());
            }
            if !initial && !mine {
                self.unread = (self.unread + 1).min(HISTORY_LIMIT);
            }
            if self.messages.len() >= HISTORY_LIMIT {
                self.messages.pop_front();
            }
            self.messages.push_back(message);
        }
    }
    pub fn rejected(&mut self) {
        self.pending = None;
    }
    pub fn sending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn submit(&mut self, link: &Link) -> Result<(), &'static str> {
        if self.pending.is_some() {
            return Ok(());
        }
        let text = self.input.text.trim();
        if text.is_empty() {
            return Err("请先输入消息");
        }
        if text.chars().count() > opphilon_room::CHAT_LIMIT
            || !text.chars().all(opphilon_room::printable)
        {
            return Err("每条消息最多 128 个可显示字符");
        }
        if !link.chat(text.to_owned()) {
            return Err("房间连接已断开");
        }
        self.pending = Some(text.to_owned());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrap_multibyte_text_without_losing_or_inserting_characters() {
        let text = "这首歌完成了\nPerfect 128  Good 2";
        let lines = wrap(text, |s| s.chars().count() as f32 * 120.);
        assert_eq!(lines.concat(), text.replace('\n', ""));
        assert!(
            lines
                .iter()
                .all(|s| !s.is_empty() && s.chars().count() <= 5)
        );
    }
}
