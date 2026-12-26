mod app;
#[cfg(target_os = "android")]
mod android_entry;
pub mod assets_pack;

pub fn run() {
    app::run();
}
pub mod audio;
pub mod data;
pub mod mobile;
pub mod phira;
pub mod play;
pub mod skin;
mod typeface;
pub mod ui;
pub mod video;

