//! Chapter deck. Panning changes the visible strip only; an explicit tap
//! unfolds a chapter and the white action button opens the selector.
use super::*;
use motion::{CARD_TOP,CARD_HEIGHT,EXPANDED,PITCH};

const PLAY_H:f32=98./1.2;
const ALL_W:f32=305.2;
const ALL_MARGIN:f32=18.;

impl App {
    fn expand_chapter(&mut self,id:usize,keyboard:bool) {
        let id=id.min(self.db.chapters.len()-1);
        if self.lib.chapter!=id {
            self.lib.chapter=id;
            self.sound("Tap3");
        }
        self.lib.deck.open(id,keyboard);
    }
    pub fn chapters(&mut self){
        let total=self.db.chapters.len();
        let dt=get_frame_time().min(0.08);
        if let Some(promo)=self.lib.banner{
            menu_bg(&format!("{}Blur",self.db.chapters[self.lib.chapter].image),0.71,self.grid_time(),0.38);
            icon(promo,800.,450.,1050.,WHITE);
            if hit()||escape(){self.lib.banner=None;self.sound("Tap2");}
            return;
        }
        self.lib.deck.tick(self.lib.chapter,total,dt);
        let scroll=&mut self.lib.deck.offset;
        let inside=(CARD_TOP-8.0..CARD_TOP+CARD_HEIGHT+8.).contains(&pointer_start().y);
        if pressed() && inside {scroll.start();}
        let limit=self.lib.deck.limit();
        let scroll=&mut self.lib.deck.offset;
        if scroll.tracking{
            if drag().x!=0. || down(){scroll.drag(-drag().x,dt,limit);}
            if released() || !down(){scroll.release(limit,0.42,0.);}
        }
        let wheel=mouse_wheel();
        if (wheel.0!=0. || wheel.1!=0.) && !scroll.tracking {
            let dir=if wheel.1!=0.{-wheel.1.signum()}else{wheel.0.signum()};
            scroll.to((scroll.target()+PITCH*dir).clamp(0.,limit));
        }
        let dir=if key(KeyCode::Right)||key(KeyCode::Down){1}else if key(KeyCode::Left)||key(KeyCode::Up){-1}else{0};
        if dir!=0 {self.expand_chapter((self.lib.chapter as i32+dir).max(0) as usize,true);}
        if key(KeyCode::Home){self.expand_chapter(0,true);}
        if key(KeyCode::End){self.expand_chapter(total-1,true);}
        let focus=self.lib.chapter;
        let current=&self.db.chapters[focus];
        bg(&format!("{}Blur",current.image),0.53);
        TriGrid::Menu.draw(self.grid_time(),1.);
        let y=CARD_TOP+46.*(1.-ease(self.page_time*3.3));
        let mut selected=None;
        let mut online=false;
        let mut play=key(KeyCode::Enter)||key(KeyCode::Space);
        let mut challenge=key(KeyCode::Tab);
        let difficulty=&self.db.songs[self.lib.song].charts[self.lib.diff].difficulty;
        for (i,p,open) in self.lib.deck.items(y){
            if p.left(y)+p.w< -42. || p.left(y+p.h)>W+42. {continue;}
            let item=&self.db.chapters[i];
            p.shadow(39.,0.69);
            if open>0.002 {p.cover(&item.image,WHITE);}
            if open<0.998{
                p.cover(&format!("{}Blur",item.image),a(WHITE,1.-open));
                p.fill(a(BLACK,(1.-open)*if p.hover(){0.21}else{0.37}));
                let short=if i==0{"Phigros"}else{item.members.first().map_or(item.subtitle.as_str(),|&s|self.db.songs[s].chapter_label.as_str())};
                let base=y+p.h-33.;
                chapter_caption(short,p.left(base)+p.w*0.60,base,61.,590.,a(WHITE,(1.-open)*0.70));
            }
            if i!=focus {
                if p.clicked(){selected=Some(i);}
                continue;
            }
            let amount=((p.w-EXPANDED+230.)/230.).clamp(0.,1.);
            if amount<=0. {continue;}
            let bottom=y+p.h;
            let bright=a(WHITE,amount);
            let top_right=p.left(y)+p.w-47.;
            let counts=self.lib.counts[i];
            if i==0{
                let panel=p.row(bottom-175.,150.);
                panel.col(0.,424.).fill(a(BLACK,0.50*amount));
                let start=p.left(bottom);
                let level=if matches!(difficulty.as_str(),"EZ"|"HD"|"IN"|"AT"){difficulty.as_str()}else{"IN"};
                label(level,start+55.,bottom-94.,123.,a(WHITE,0.22*amount));
                draw_counts(counts,start+86.,bottom-66.,amount);
                let all=p.row(bottom-18.-PLAY_H,PLAY_H).col(p.w-ALL_W-ALL_MARGIN,ALL_W);
                let course=all.offset(slant(PLAY_H+1.5),-PLAY_H-1.5);
                for (area,txt) in [(course,"课题模式"),(all,"全部歌曲")]{
                    area.fill(a(WHITE,amount*if area.hover(){1.}else{0.91}));
                    area.caption(txt,29.,a(BLACK,amount));
                }
                if amount>0.75{challenge|=course.clicked();play|=all.clicked();}
            }else{
                let extra=matches!(item.image.as_str(),"ExtraSP"|"ExtraDL"|"Phira");
                if extra{
                    p.row(y,154.).shade(a(BLACK,0.60*amount),a(BLACK,0.));
                }
                p.row(bottom-151.,151.).shade(a(BLACK,0.),a(BLACK,amount*if extra{0.83}else{0.59}));
                let name=if item.image=="Single"{"单曲 精选集"}else{&item.name};
                let size=if name.chars().count()>14{28.}else{40.};
                if extra {right(name,top_right+1.5,y+49.,size,a(BLACK,amount*0.54));}
                right(name,top_right,y+47.,size,bright);
                if item.image=="Phira" {
                    let offline=p.row(bottom-PLAY_H,PLAY_H).col(p.w-240.,240.);
                    let discover=offline.offset(slant(PLAY_H+2.),-PLAY_H-2.);
                    discover.fill(a(WHITE,amount*if discover.hover(){1.}else{0.94}));
                    workshop::download_symbol(discover.cx()-79.,discover.cy(),0.82,a(INK,amount));
                    center("在线谱面",discover.cx()+16.,discover.cy(),28.,a(INK,amount));
                    offline.fill(a(BLACK,amount*if offline.hover(){0.85}else{0.61}));
                    offline.caption(&format!("已下载   {}",item.members.len()),27.,bright);
                    draw_counts(counts,p.left(bottom)+65.,bottom-55.,amount);
                    if amount>0.75{
                        online|=discover.clicked();
                        play|=offline.clicked();
                    }
                    continue;
                }
                if item.image.starts_with("MainStory")&&item.image!="MainStoryLegacy" || item.image.starts_with("SideStory"){
                    fit(&item.subtitle,p.left(y+45.)+22.,y+42.,19.,196.,bright);
                }
                draw_counts(counts,p.left(bottom)+65.,bottom-55.,amount);
                let action=p.row(bottom-PLAY_H,PLAY_H).col(p.w-209.,209.);
                action.fill(a(WHITE,amount*if action.hover(){0.90}else{1.}));
                let col=a(BLACK,amount);
                play_triangle(action.cx()-58.,action.cy(),25.,3.,col);
                center("P L A Y",action.cx()+28.,action.cy(),38.,col);
                if amount>0.75&&action.clicked(){play=true;}
            }
        }
        if let Some(id)=selected{self.expand_chapter(id,false);}
        if online||key(KeyCode::P){self.sound("Tap1");self.open_phira();return;}
        if corner("收集品icon",true)||key(KeyCode::C){self.sound("openSaturnOS");self.go(SaturnBoot);return;}
        if corner("setting",false)||key(KeyCode::S){self.sound("Tap1");self.open_settings(0);return;}
        if challenge||play{
            self.sound("Tap1");self.select_chapter(if challenge{0}else{focus},challenge);return;
        }
        if escape(){self.go(Splash(self.cfg.splash));return;}
        let promo=((self.page_time/6.) as i32)%2==0;
        let (img,poster,size)=if promo{("Rizline_CN0","RizlinePromoZhHans",495.)}else{("JoinQQGuildBanner","JoinQQGuildPromo",441.)};
        icon(img,if promo{227.}else{216.},bottom()-68.,size,WHITE);
        if clicked(0.,bottom()-110.,size-30.,106.){self.lib.banner=Some(poster);self.sound("Tap1");}
    }
}
fn draw_counts(counts:[usize;4],x:f32,y:f32,opacity:f32){
    for (j,n) in counts.into_iter().enumerate(){
        let xx=x+j as f32*85.;
        center(&n.to_string(),xx,y,28.,a(WHITE,opacity));
        center(["All","Clear","Full Combo","Phi"][j],xx,y+16.,13.,a(WHITE,opacity));
    }
}
pub fn play_triangle(x:f32,y:f32,h:f32,thickness:f32,c:Color){
    let left=x-h*0.29;
    let right=x+h*0.58;
    draw_triangle_lines(vec2(left,y-h/2.),vec2(left,y+h/2.),vec2(right,y),thickness,c);
}
