//! Native desktop picker and the corresponding in-game list of mobile files.
use super::*;
use std::path::PathBuf;

const ROWS: usize = 6;
#[derive(Default)]
pub(super) struct Picker {
    paths: Vec<PathBuf>,
    page: usize,
}

impl Picker {
    pub fn active(&self) -> bool { !self.paths.is_empty() }

    pub fn open(&mut self, title:&str, extensions:&[&str], mobile:impl FnOnce()->Vec<PathBuf>,
                missing:&str) -> Result<Option<PathBuf>,String> {
        if crate::mobile::available() {
            self.paths=mobile();
            self.page=0;
            return match self.paths.len() {
                0=>Err(missing.to_owned()),
                1=>Ok(self.paths.pop()),
                _=>Ok(None),
            };
        }
        #[cfg(any(target_os="windows",target_os="macos",target_os="linux"))]
        return Ok(rfd::FileDialog::new().set_title(title).add_filter(title,extensions).pick_file());
        #[cfg(not(any(target_os="windows",target_os="macos",target_os="linux")))]
        { let _=(title,extensions); Ok(None) }
    }

    pub fn show(&mut self, title_text:&str) -> Option<PathBuf> {
        let panel=Plate::new(287.,85.,1040.,730.);
        full_rect(a(BLACK,0.48));
        panel.fill(a(BLACK,0.85));
        center(title_text,802.,150.,37.,WHITE);
        let n=self.paths.len().div_ceil(ROWS);
        for i in 0..ROWS {
            let index=self.page*ROWS+i;
            let Some(path)=self.paths.get(index) else {break;};
            let item=panel.row(206.+i as f32*78.,67.).col(65.,910.);
            item.fill(a(WHITE,if item.hover(){0.22}else{0.09}));
            let caption=path.file_name().unwrap_or_default().to_string_lossy();
            trimmed(&caption,item.x+38.,item.cy(),26.,820.,WHITE);
            if item.clicked() {
                let chosen=self.paths.swap_remove(index);
                self.paths.clear();
                return Some(chosen);
            }
        }
        let by=step();
        if (button("上一页",447.,715.,212.,60.,false)||by<0) && self.page>0 {self.page-=1;}
        if (button("下一页",941.,715.,212.,60.,false)||by>0) && self.page+1<n {self.page+=1;}
        center(&format!("{} / {n}",self.page+1),800.,745.,24.,WHITE);
        if back(){self.paths.clear();}
        None
    }
}
