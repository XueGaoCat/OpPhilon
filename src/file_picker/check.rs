//! Exercise the same UI hit boxes as mouse/touch input in --smoke.
//! Use an isolated synthetic inbox even if the user has populated Downloads.
use super::*;

impl App{
    async fn listing(&mut self)->&Panel{
        let start=std::time::Instant::now();
        loop{
            self.inspect(1.).await;
            let browser=&self.picker.panel.as_ref().expect("file picker closed").browser;
            assert!(browser.error.is_empty(),"{}",browser.error);
            if !browser.busy(){break;}
            assert!(start.elapsed().as_secs()<8,"directory read timed out");
        }
        self.picker.panel.as_ref().unwrap()
    }

    pub(in crate::app) async fn check_picker(&mut self){
        assert!(self.temporary);
        let previous=layout();
        let root=std::env::temp_dir().join(format!("opphilon-picker-{}-{}",std::process::id(),get_time().to_bits()));
        fs::create_dir(&root).unwrap();
        let charts=root.join("Charts");
        fs::create_dir(&charts).unwrap();
        fs::create_dir(charts.join("精选")).unwrap();
        for name in ["精选/Test.pec","Ain Soph Aur.pez","Christmas.zip","Waltz.rpe",
            "Zeta.pec","夜航.json","音符实验室.pez","镜面之旅.zip","银河漫游.zip","info.json","audio.ogg","extra.json"]{
            fs::write(charts.join(name),b"fixture").unwrap();
        }
        let places=Places::new(root.clone(),Kind::Charts,true);
        self.picker.open_at(Kind::Charts,places,charts.clone());
        let screen=self.listing().await;
        assert_eq!(screen.browser.visible.len(),9);
        assert!(screen.browser.parent().is_none());
        self.tap(746.,381.).await;
        assert_eq!(self.listing().await.browser.chosen.len(),1);
        self.tap(750.,315.).await;
        let browser=&self.listing().await.browser;
        assert_eq!(browser.dir,charts.join("精选"));
        self.tap(753.,315.).await;
        assert_eq!(self.listing().await.browser.chosen.len(),2);
        self.tap(593.,195.).await;
        assert_eq!(self.listing().await.browser.dir,charts);
        self.tap(550.,254.).await;
        assert_eq!(self.listing().await.browser.chosen.len(),9);
        self.tap(550.,254.).await;
        assert_eq!(self.listing().await.browser.chosen.len(),1);
        self.tap(750.,445.).await;
        assert_eq!(self.listing().await.browser.chosen.len(),2);
        clear_background(BLACK);begin_pointer(motion::idle_position(),false,false,false);
        self.draw();screenshot("files-charts");next_frame().await;
        self.tap(1010.,791.).await;
        assert!(!self.picker.active());
        assert!(layout()==previous);
        // Test the actual entry point from a regular (non-community) chapter.
        if cfg!(any(windows,target_os="android")){
            LAST.with_borrow_mut(|dirs|dirs[Kind::Charts as usize]=Some(charts.clone()));
            self.tap(469.,top()+55.).await;
            assert!(self.picker.active());
            self.tap(1010.,791.).await;
            assert!(!self.picker.active());
        }
        for kind in [Kind::Packs,Kind::Fonts,Kind::Skins]{
            let dir=root.join(kind.folder());
            fs::create_dir(&dir).unwrap();
            for name in ["A.zip","B.zip","audio.ogg"]{fs::write(dir.join(name),[]).unwrap();}
            self.picker.open_at(kind,Places::new(root.clone(),kind,true),dir);
            assert_eq!(self.listing().await.browser.visible.len(),2);
            self.tap(749.,315.).await;
            self.tap(749.,381.).await;
            let chosen=&self.listing().await.browser.chosen;
            assert_eq!(chosen.len(),if kind.multiple(){2}else{1});
            assert!(chosen.iter().any(|file|file.ends_with("B.zip")));
            self.tap(1010.,791.).await;
            assert!(!self.picker.active());
        }
        LAST.with_borrow_mut(|dirs|*dirs=Default::default());
        fs::remove_dir_all(root).unwrap();
    }
}
