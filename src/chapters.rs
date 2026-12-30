//! Chapter deck. Panning changes the visible strip only; an explicit tap
//! unfolds a chapter and the white action button opens the selector.
use super::*;
use motion::{CARD_TOP,CARD_HEIGHT,EXPANDED,PITCH};

const PLAY_H:f32=98./1.2;
const ALL_W:f32=305.2;
const ALL_MARGIN:f32=18.;
const ACTION_GAP:f32=1.5;

/// Keep both columns on the card's own slanted grid as the deck slides.
fn all_song_actions(card:Plate)->[Plate;4]{
    let lower=card.row(card.y+card.h-ALL_MARGIN-PLAY_H,PLAY_H);
    let upper=card.row(lower.y-PLAY_H-ACTION_GAP,PLAY_H);
    let right=card.w-ALL_MARGIN-ALL_W;
    let left_width=right-ALL_MARGIN-ACTION_GAP;
    [upper.col(ALL_MARGIN,left_width),upper.col(right,ALL_W),
        lower.col(ALL_MARGIN,left_width),lower.col(right,ALL_W)]
}

fn chapter_blur(db:&Data,index:usize)->String{
    let chapter=&db.chapters[index];
    if chapter.image==data::CUSTOM{
        chapter.members.last().map_or_else(||"AllSongBlur".into(),|&i|db.songs[i].blur.clone())
    }else{format!("{}Blur",chapter.image)}
}

fn custom_card(p:Plate,cover:Option<&str>,open:f32){
    p.cover(cover.unwrap_or("AllSongBlur"),WHITE);
    p.shade(a(color_u8!(3,35,65,255),if cover.is_some(){0.42}else{0.88}),
            a(color_u8!(11,62,74,255),if cover.is_some(){0.51}else{0.76}));
    // A stack of slanted chart sheets, kept inside the moving card.
    let u=((p.w-94.)/480.).clamp(0.,1.);
    if u<=0.01{return;}
    let (cx,cy)=(p.cx(),p.cy()-13.);
    let color=a(WHITE,u*open);
    for i in 0..3{
        let dx=(i as f32-1.)*27.*u;
        let sheet=Plate::new(cx-104.*u+dx,cy-117.*u+dx,208.*u,234.*u);
        sheet.fill(a(color,0.29+0.29*i as f32));
        sheet.row(sheet.y+4.*u,sheet.h-8.*u).col(4.*u,sheet.w-8.*u)
            .shade(a(color_u8!(18,46,68,255),open),a(color_u8!(10,30,44,255),open));
        if i==2{
            for (y,width) in [(-74.,114.),(-53.,74.)]{
                sheet.row(sheet.cy()+y*u,6.*u).col(32.*u,width*u).fill(a(color,0.68));
            }
            let mark=sheet.row(sheet.cy()-18.*u,88.*u);
            mark.col(97.*u,14.*u).fill(a(CYAN_LIGHT,u*open));
            mark.row(mark.cy()-7.*u,14.*u).col(60.*u,88.*u).fill(a(CYAN_LIGHT,u*open));
        }
    }
}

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
        if self.board.visible(){
            menu_bg(&chapter_blur(&self.db,self.lib.chapter),0.71,self.grid_time(),0.38);
            self.announcement_panel();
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
        bg(&chapter_blur(&self.db,focus),0.53);
        TriGrid::Menu.draw(self.grid_time(),1.);
        let y=CARD_TOP+46.*(1.-ease(self.page_time*3.3));
        let mut selected=None;
        let mut online=false;
        let mut import=key(KeyCode::I)&&current.image==data::CUSTOM||search::ctrl()&&key(KeyCode::O);
        let mut tutorial=false;
        let mut play=key(KeyCode::Enter)||key(KeyCode::Space);
        let mut challenge=key(KeyCode::Tab);
        let mut multiplayer=key(KeyCode::M);
        let difficulty=&self.db.songs[self.lib.song].charts[self.lib.diff].difficulty;
        for (i,p,open) in self.lib.deck.items(y){
            if p.left(y)+p.w< -42. || p.left(y+p.h)>W+42. {continue;}
            let item=&self.db.chapters[i];
            p.shadow(39.,0.69);
            let custom=item.image==data::CUSTOM;
            if custom{
                let art=item.members.last().map(|&s|if open>0.5{&self.db.songs[s].cover}else{&self.db.songs[s].blur});
                custom_card(p,art.map(String::as_str),open);
            }else if open>0.002 {p.cover(&item.image,WHITE);}
            if open<0.998{
                if !custom{p.cover(&format!("{}Blur",item.image),a(WHITE,1.-open));}
                p.fill(a(BLACK,(1.-open)*if p.hover(){0.21}else{0.37}));
                let short=match item.image.as_str(){
                    "AllSong"=>"Phigros",
                    "ExtraSP"|data::CUSTOM=>&item.subtitle,
                    _ if item.missing() && item.subtitle=="额外章节"=>&item.name,
                    _=>item.members.first().map_or(item.subtitle.as_str(),|&s|self.db.songs[s].chapter_label.as_str()),
                };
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
                let [room,course,stats,all]=all_song_actions(p);
                stats.fill(a(BLACK,0.50*amount));
                if item.missing(){
                    middle("已安装必备底包",stats.cx()+4.,stats.cy()-14.,24.,stats.w-25.,bright);
                    middle("选择章节包即可添加歌曲",stats.cx()-3.,stats.cy()+15.,18.,stats.w-25.,a(WHITE,0.76*amount));
                }else{
                    let level=if matches!(difficulty.as_str(),"EZ"|"HD"|"IN"|"AT"){difficulty.as_str()}else{"IN"};
                    let k=(stats.w/(EXPANDED-2.*ALL_MARGIN-ALL_W-ACTION_GAP)).min(1.);
                    center(level,stats.x+67.*k,stats.cy(),81.*k,a(WHITE,0.20*amount));
                    draw_scaled_counts(counts,stats.cx()-127.5*k,stats.cy()-7.*k,amount,k);
                }
                room.fill(a(BLACK,amount*if room.hover(){0.87}else{0.69}));
                room.col(0.,5.).fill(a(CYAN_LIGHT,amount));
                room.caption("多人联机",29.,bright);
                if amount>0.75{multiplayer|=room.clicked();}
                let captions=if item.missing(){["游玩教学","导入章节包"]}else{["课题模式","全部歌曲"]};
                for (area,txt) in [(course,captions[0]),(all,captions[1])]{
                    area.fill(a(WHITE,amount*if area.hover(){1.}else{0.91}));
                    area.caption(txt,29.,a(BLACK,amount));
                }
                if amount>0.75{
                    if item.missing(){tutorial|=course.clicked();}else{challenge|=course.clicked();}
                    play|=all.clicked();
                }
            }else{
                let extra=item.community()||matches!(item.image.as_str(),"ExtraSP"|"ExtraDL");
                if extra{
                    p.row(y,154.).shade(a(BLACK,0.60*amount),a(BLACK,0.));
                }
                p.row(bottom-151.,151.).shade(a(BLACK,0.),a(BLACK,amount*if extra{0.83}else{0.59}));
                let name=if item.image=="Single"{"单曲 精选集"}else{&item.name};
                let size=if name.chars().count()>14{28.}else{40.};
                if extra {right(name,top_right+1.5,y+49.,size,a(BLACK,amount*0.54));}
                right(name,top_right,y+47.,size,bright);
                if item.community() {
                    let offline=p.row(bottom-PLAY_H,PLAY_H).col(p.w-240.,240.);
                    let discover=offline.offset(slant(PLAY_H+2.),-PLAY_H-2.);
                    discover.fill(a(WHITE,amount*if discover.hover(){1.}else{0.94}));
                    workshop::download_symbol(discover.cx()-79.,discover.cy(),0.82,a(INK,amount));
                    center(if custom{"导入谱面"}else{"在线谱面"},discover.cx()+16.,discover.cy(),28.,a(INK,amount));
                    offline.fill(a(BLACK,amount*if offline.hover(){0.85}else{0.61}));
                    let title=if custom{"已导入"}else{"已下载"};
                    offline.caption(&format!("{title}   {}",item.members.len()),27.,bright);
                    if custom && item.members.is_empty(){
                        let hint=if crate::mobile::available(){"点「导入谱面」选择本地文件"}else{"拖入文件，或按 I 选择谱面"};
                        fit(hint,p.left(bottom)+53.,bottom-75.,22.,367.,bright);
                        fit("PEZ  /  ZIP  /  PEC  /  JSON",p.left(bottom)+44.,bottom-40.,18.,360.,a(WHITE,0.72*amount));
                    }else{draw_counts(counts,p.left(bottom)+65.,bottom-55.,amount);}
                    if amount>0.75{
                        if custom{import|=discover.clicked();}else{online|=discover.clicked();}
                        play|=offline.clicked();
                    }
                    continue;
                }
                if item.image.starts_with("MainStory")&&item.image!="MainStoryLegacy" || item.image.starts_with("SideStory"){
                    fit(&item.subtitle,p.left(y+45.)+22.,y+42.,19.,196.,bright);
                }
                if item.missing(){
                    fit("未安装",p.left(bottom)+55.,bottom-44.,26.,348.,bright);
                }else{draw_counts(counts,p.left(bottom)+65.,bottom-55.,amount);}
                let action=p.row(bottom-PLAY_H,PLAY_H).col(p.w-209.,209.);
                action.fill(a(WHITE,amount*if action.hover(){0.90}else{1.}));
                let col=a(BLACK,amount);
                if item.missing(){
                    action.caption("导入章节包",27.,col);
                }else{
                    play_triangle(action.cx()-58.,action.cy(),25.,3.,col);
                    center("P L A Y",action.cx()+28.,action.cy(),38.,col);
                }
                if amount>0.75&&action.clicked(){play=true;}
            }
        }
        if let Some(id)=selected{self.expand_chapter(id,false);}
        if multiplayer{self.open_multiplayer();return;}
        if tutorial{self.return_to=Chapters;self.tutorial();return;}
        if import{self.pick_charts();return;}
        if online||key(KeyCode::P){self.sound("Tap1");self.open_phira();return;}
        if corner("收集品icon",true)||key(KeyCode::C){self.sound("openSaturnOS");self.go(SaturnBoot);return;}
        if corner("setting",false)||key(KeyCode::S){self.sound("Tap1");self.open_settings(0);return;}
        if challenge||play{
            self.sound("Tap1");self.select_chapter(if challenge{0}else{focus},challenge);return;
        }
        if escape(){self.go(Splash(self.cfg.splash));return;}
        self.announcement_button();
    }
}
fn draw_counts(counts:[usize;4],x:f32,y:f32,opacity:f32){
    draw_scaled_counts(counts,x,y,opacity,1.);
}
fn draw_scaled_counts(counts:[usize;4],x:f32,y:f32,opacity:f32,k:f32){
    for (j,n) in counts.into_iter().enumerate(){
        let xx=x+j as f32*85.*k;
        center(&n.to_string(),xx,y,28.*k,a(WHITE,opacity));
        center(["All","Clear","Full Combo","Phi"][j],xx,y+16.*k,13.*k,a(WHITE,opacity));
    }
}
pub fn play_triangle(x:f32,y:f32,h:f32,thickness:f32,c:Color){
    let left=x-h*0.29;
    let right=x+h*0.58;
    draw_triangle_lines(vec2(left,y-h/2.),vec2(left,y+h/2.),vec2(right,y),thickness,c);
}
