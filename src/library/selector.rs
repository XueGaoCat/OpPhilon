use super::*;
use chapters::play_triangle;
use motion::COVER_HEIGHT;

pub(in crate::app) const ACTIVE_Y:f32=360.9;
pub(in crate::app) const TOOLBAR:Plate=Plate::top(221.5,8.33,665.,93.33);
pub(in crate::app) const INFO:Plate=Plate::top(688.45,649.1,698.4,65.83);
const MIRROR:Plate=Plate::top(661.5,747.7,113.6,41.67);
pub const fn cover_panel()->Plate{Plate::top(814.,182.6,698.2,COVER_HEIGHT)}

/// Song and room selectors share the white hit strip and the smaller
/// coloured marker. The space beside a marker is still tappable.
pub(in crate::app) struct DifficultyStrip {
    pub rail: Plate,
    count:f32,
    step:f32,
}
impl DifficultyStrip {
    pub fn new(panel:Plate,count:f32)->Self{
        let n=count.max(1.);
        let width=if n<=2.{95.+(n-1.)*84.}
            else if n<=3.{179.+(n-2.)*91.8}
            else if n<=4.{270.8+(n-3.)*57.2}
            // Server packs may also expose both Legacy difficulty variants.
            else{(n*82.).min(492.)};
        let step=if n<=3.{96.}else if n<=4.{96.+(83.25-96.)*(n-3.)}else{width/n};
        Self{rail:panel.col(0.,width),count:n,step}
    }
    pub fn center_x(&self,i:f32)->f32{self.rail.cx()+(i-(self.count-1.)*0.5)*self.step}
    pub fn hit_area(&self,i:usize,total:usize)->Plate{
        let x=self.center_x(i as f32);
        let left=if i==0{self.rail.x}else{x-self.step/2.};
        let right=if i+1==total{self.rail.x+self.rail.w}else{x+self.step/2.};
        Plate::new(left,self.rail.cy()-36.25,right-left,72.5)
    }
    fn marker(&self,index:f32)->Plate{
        let w=68f32.min(self.step);
        Plate::new(self.center_x(index)-w/2.,self.rail.cy()-36.25,w,72.5)
    }
    pub fn selected(&self,index:f32,value:&str,name:&str,color:Color){
        let chip=self.marker(index);
        chip.shadow(17.,0.64);
        chip.fill(color);
        middle(value,chip.cx(),chip.cy()-6.3,31.,(chip.w-16.).max(1.),WHITE);
        middle(name,chip.cx(),chip.cy()+14.5,15.,(chip.w-8.).max(1.),WHITE);
    }
}

pub fn rank(stats:Stats,x:f32,y:f32,size:f32){
    let name=match grade(stats){
        "φ"=>"phi15phi","V"=>"V15V","FC"=>"V15FC","S"=>"S15S","A"=>"A15A",
        "B"=>"B15B","C"=>"C15C",_=>"F15F"
    };
    icon(name,x,y,size,WHITE);
}

fn level_text(c:&data::Chart)->String{
    if c.level==0.{"?".into()}else{(c.level as u32).to_string()}
}
pub fn draw_selection(song:&data::Song,d:usize,offset:Vec2){
    let c=&song.charts[d];
    draw_selection_label(&song.title,&song.composer,&level_text(c),&c.short_name().replace("_Error","?"),offset);
}
pub(in crate::app) fn draw_selection_label(title:&str,composer:&str,level:&str,difficulty:&str,offset:Vec2){
    let p=Plate::top(134.9,ACTIVE_Y-60.,585.,120.).offset(offset.x,offset.y);
    let chip=Plate::top(581.6,ACTIVE_Y-65.83,124.6,131.66).offset(offset.x,offset.y);
    p.fill(a(BLACK,0.57));
    let x=159.+offset.x;
    let y=ACTIVE_Y+offset.y;
    trimmed(title,x,y-15.,48.,382.,WHITE);
    trimmed(composer,x,y+31.5,24.,369.,WHITE);
    chip.shadow(15.,0.45);
    chip.fill(WHITE);
    center(level,chip.cx()+2.,y-8.,58.,INK);
    middle(difficulty,chip.cx()+2.,y+28.,20.,98.,INK);
}
pub fn draw_art(p:Plate,name:&str,mirror:bool){
    p.cover(name,WHITE);
    if mirror{icon("mirror",p.left(p.y+42.)+46.,p.y+42.,119.,WHITE);}
}
fn draw_cover_slice(p:Plate,dy:f32,name:&str){
    let top=dy.max(0.);
    let bottom=(p.h+dy).min(p.h);
    if bottom<=top{return;}
    let t=texture(name);
    let scale=((p.w+slant(p.h))/t.width()).max(p.h/t.height());
    let vertex=|h:f32,side:f32|{
        let x=p.left(p.y+h)+p.w*side;
        let u=0.5+(x-p.cx())/(t.width()*scale);
        let v=0.5+(h-dy-p.h/2.)/(t.height()*scale);
        Vertex::new(x,p.y+h,0.,u.clamp(0.,1.),v.clamp(0.,1.),WHITE)
    };
    draw_mesh(&Mesh{vertices:vec![vertex(top,0.),vertex(top,1.),vertex(bottom,1.),vertex(bottom,0.)],
        indices:vec![0,1,2,0,2,3],texture:Some(t)});
}

pub(in crate::app) fn labelled_arrow(x:f32,y:f32,down:bool){
    let sign=if down{1.}else{-1.};
    draw_line(x,y-8.*sign,x,y+9.*sign,1.7,WHITE);
    draw_line(x,y+9.*sign,x-5.,y+3.*sign,1.7,WHITE);
    for j in 0..3{
        let yy=y-7.+j as f32*7.;
        draw_line(x+4.,yy,x+16.+j as f32*2.,yy,1.4,WHITE);
    }
}
impl App{
    fn draw_row(&self,id:usize,panel:Plate,level:&str){
        let track=&self.db.songs[id];
        let left=panel.x.max(bounds().x)+19.;
        let end=panel.x+panel.w;
        let y=panel.cy();
        let art=Plate::new(left,y-26.,83.,52.);
        let text_x=if end-left>432.{
            art.fill(BLACK);
            if !track.thumb.is_empty(){art.cover(&track.thumb,a(WHITE,0.86));}
            left+105.
        }else{left};
        let width=(end-139.-text_x).max(115.);
        trimmed(&track.title,text_x,y-12.,26.,width,WHITE);
        trimmed(&track.composer,text_x-6.,y+17.,17.,width+4.,a(WHITE,0.69));
        if let Some(dx)=track.charts.iter().position(|c|c.key_name()==level)
            .or_else(||track.charts.iter().position(|c|c.difficulty==level||c.short_name()==level))
            .or_else(||self.db.chapters[self.lib.chapter].community().then_some(0)){
            let b=self.cfg.best(track,dx);
            if b.total>0{rank(b,end-106.,y,51.);}
            center(&level_text(&track.charts[dx]),end-50.,y,38.,WHITE);
        }else{
            center("–",end-50.,y,27.,a(WHITE,0.4));
        }
    }
    fn draw_list(&mut self,slide:f32)->Option<usize>{
        let lib=&self.lib;
        let song=&self.db.songs[lib.song];
        let level=song.charts[lib.diff].key_name();
        let (rows,pos)=lib.displayed();
        let mut tapped=None;
        // Clip both artwork and text below the fixed toolbar.
        let lane=Plate::top(225.-slide,0.,563.,H);
        let (y0,y1)=(top()+105.,bottom());
        lane.row(y0,y1-y0).fill(a(BLACK,0.29));
        // The list is masked behind a fixed ribbon, keeping the title steady
        // even if a fling advances several songs within one refresh.
        for above in [true,false] {
            let (visible,origin)=if above{(y0..ACTIVE_Y-60.,ACTIVE_Y-18.33)}
                else{(ACTIVE_Y+60. ..y1,ACTIVE_Y+18.33)};
            clip_rows(visible.start,visible.end,||{
                let first=(pos+(visible.start-origin)/LIST_STEP-0.5).ceil().max(0.) as usize;
                let end=(pos+(visible.end-origin)/LIST_STEP+0.5).ceil().max(0.) as usize;
                for (j,&id) in rows.iter().enumerate().take(end).skip(first){
                    let d=j as f32-pos;
                    if id==lib.song&&d.abs()<0.24 {continue;}
                    let y=origin+LIST_STEP*d;
                    let row=lane.row(y-LIST_STEP/2.,LIST_STEP);
                    let inside=|p:Vec2| visible.contains(&p.y) && row.contains(p);
                    let opacity=smooth((y-y0+8.)/52.)*smooth((y1-y+23.)/42.);
                    if opacity<0.01{continue;}
                    if !self.gallery && inside(mouse()){row.fill(a(WHITE,0.056*opacity));}
                    with_alpha(opacity,||self.draw_row(id,row,level));
                    if activated(inside){tapped=lib.list.iter().position(|&song|song==id);}
                }
            });
        }
        draw_selection(song,lib.diff,vec2(-slide,0.));
        tapped
    }
    fn song_cover(&mut self,p:Plate){
        let lib=&self.lib;
        let song=&self.db.songs[lib.song];
        let d=lib.diff;
        let chart=&song.charts[d];
        let mirror=self.cfg.mirror&&!lib.challenge;
        p.shadow(13.,0.36);
        let (rows,pos)=lib.displayed();
        if (lib.scroll.moving()||lib.shuffling()) && rows.len()>1{
            let u=pos.clamp(0.,(rows.len()-1) as f32);
            let start=u.floor() as usize;
            for (i,&song_id) in rows.iter().enumerate().skip(start).take(2){
                let s=&self.db.songs[song_id];
                let dx=s.diff(&chart.difficulty);
                let image=s.charts[dx].cover.as_deref().unwrap_or(&s.thumb);
                draw_cover_slice(p,(i as f32-u)*p.h,image);
            }
            if mirror{icon("mirror",p.left(p.y+42.)+46.,p.y+42.,119.,WHITE);}
        }else{draw_art(p,song.art(d),mirror);}
        if lib.detail{
            p.fill(a(BLACK,0.82));
            for (i,(name,val)) in [("Title",&song.title),("Music",&song.composer),("Illustration",&song.illustrator),("Chart",&chart.charter)].iter().enumerate(){
                let y=p.cy()+(i as f32-1.5)*73.;
                let x=p.left(y)+219.;
                right(name,x-22.,y,24.,a(WHITE,0.63));
                fit(val,x,y,29.,427.,WHITE);
            }
            if p.clicked() || escape(){self.lib.detail=false;self.sound("songInfoHide");}
        }
    }
    fn difficulty(&mut self,p:Plate){
        let s=&self.db.songs[self.lib.song];
        let current=self.lib.diff;
        let c=&s.charts[current];
        let count=s.charts.iter().filter(|c|standard(&c.difficulty)).count();
        let n=count.max(1);
        // The strip layout follows an animated count so that songs with a
        // different number of charts expand or collapse without a jump.
        let grow=self.lib.diff_count.pos.clamp(1.,4.);
        let strip=DifficultyStrip::new(p,grow);
        let group=strip.rail;
        p.fill(a(BLACK,0.29));
        group.fill(WHITE);
        let mut change=None;
        let badge=self.lib.badge.pos.clamp(0.,(grow-1.).max(0.));
        for (i,chart) in s.charts.iter().take(n).enumerate(){
            let x=strip.center_x(i as f32);
            let vis=(grow-i as f32).clamp(0.,1.);
            if vis<=0.01{continue;}
            center(&level_text(chart),x,group.cy()-6.3,31.,a(INK,vis));
            middle(&chart.difficulty,x,group.cy()+14.5,15.,69.,a(INK,vis));
            if strip.hit_area(i,n).clicked(){change=Some(i);}
        }
        if current<n{
            // The selected row and score update immediately. The moving badge
            // keeps its own label and interpolated level above the white strip.
            let prev=self.lib.previous_diff.and_then(|i|s.charts.get(i)).filter(|_|self.lib.badge.moving());
            let progress=self.lib.previous_diff.map(|i|1.-(current as f32-badge).abs()/(current.abs_diff(i).max(1) as f32))
                .unwrap_or(1.).clamp(0.,1.);
            let to=diff_color(&c.difficulty);
            let from=prev.map(|k|diff_color(&k.difficulty)).unwrap_or(to);
            let color=Color::new(from.r+(to.r-from.r)*progress,from.g+(to.g-from.g)*progress,from.b+(to.b-from.b)*progress,1.);
            let value=if let Some(k)=prev {
                (k.level.floor()+(c.level.floor()-k.level.floor())*progress).round().to_string()
            }else{level_text(c)};
            strip.selected(badge,&value,&c.difficulty,color);
        }
        if !self.lib.challenge{
            let best=self.cfg.best(s,current);
            let score_x=p.x+354.;
            fit(&format!("{:07}",best.score),score_x,p.cy(),41.,190.,WHITE);
            fit(&format!("{:.2}%",best.accuracy*100.),score_x+193.,p.cy()+10.,16.,75.,a(WHITE,0.88));
            if best.total>0{rank(best,score_x+308.,p.cy()-13.,88.);}
            else{icon("NEW",score_x+308.,p.cy()-7.,58.,a(WHITE,0.65));}
            let mut x=MIRROR.x+137.;
            let legacy_pair=s.charts.iter().filter(|k|k.difficulty=="Legacy").count()>1;
            for (i,extra) in s.charts.iter().enumerate().skip(n){
                let width=if legacy_pair{157.}else{113.};
                let control=Plate::new(x,MIRROR.y,width,MIRROR.h);
                let active=i==current;
                control.fill(if active{WHITE}else{a(BLACK,0.65)});
                let label=if legacy_pair&&extra.difficulty=="Legacy" {
                    if extra.source=="LY"{"Legacy 导入"}else{"Legacy 4.1"}.to_owned()
                }else{extra.difficulty.replace("_Error"," ?")};
                control.caption(&label,20.,if active{INK}else{WHITE});
                if control.clicked(){change=Some(if active{s.diff("IN")}else{i});}
                x+=width+12.;
            }
        }
        if let Some(i)=change{self.change_diff(i);}
    }
    fn toolbar(&mut self,interactive:bool)->bool{
        if self.multi.active(){return self.room_picker_toolbar(interactive);}
        let dy=top();
        // On tall windows the header moves up, but stays clear of the profile.
        let dx=0.;
        let bar=TOOLBAR.offset(dx,dy);
        bar.fill(a(BLACK,0.63));
        let pos=239.+dx;
        label("排序方式",pos,37.+dy,17.,WHITE);
        labelled_arrow(pos+3.,70.+dy,self.lib.reverse);
        label(["默认","曲名","难度","成绩"][self.lib.order],270.+dx,70.+dy,23.,WHITE);
        for (x,ico,text,size) in [(601.5,"Random","随机",39.),(718.5,"setting","设置",30.)]{
            icon(ico,x+dx,44.+dy,size,WHITE);
            center(text,x+dx,74.+dy,16.,WHITE);
        }
        let skins=bar.col(567.,98.);
        let active=self.cfg.skin.is_some();
        let accent=if active{CYAN_LIGHT}else{WHITE};
        if active||skins.hover(){skins.fill(a(CYAN_LIGHT,if skins.hover(){0.25}else{0.13}));}
        let (x,y)=(skins.cx()+5.,44.+dy);
        // Stacked sheets distinguish the material switcher from Settings.
        quad(x-14.,y-12.,28.,15.,8.,accent);
        quad(x-14.,y+7.,28.,4.,2.,accent);
        center("材质包",x,74.+dy,16.,accent);
        Plate::new(660.+dx,33.+dy,1.,44.).fill(a(WHITE,0.65));
        if interactive&&(skins.clicked()||key(KeyCode::K)){self.sound("Tap1");self.open_skins();return true;}
        let arrow=bar.col(0.,56.);
        let chapter=&self.db.chapters[self.lib.chapter];
        let order=bar.col(56.,128.);
        if !self.lib.challenge{
            let custom=chapter.image==data::CUSTOM;
            let phira=chapter.image==crate::phira::CHAPTER;
            let online=bar.col(184.,148.);
            online.fill(a(CYAN_LIGHT,if online.hover(){0.25}else{0.11}));
            workshop::download_symbol(online.cx(),online.cy()-12.,0.8,CYAN_LIGHT);
            center(if phira{"在线谱面"}else{"导入谱面"},online.cx()-5.,online.cy()+20.,17.,WHITE);
            let open=search::ctrl()&&key(KeyCode::O);
            if interactive&&(online.clicked()||custom&&key(KeyCode::I)||phira&&key(KeyCode::P)||open){
                if phira&&!open{self.sound("Tap1");self.open_phira();}else{
                    self.lib.settle(&self.db);
                    self.pick_charts();
                }
                return true;
            }
        }else{
            bar.col(184.,148.).caption("课题模式",21.,CYAN_LIGHT);
        }
        if !interactive{return true;}
        let random=bar.col(334.,117.);
        let settings=bar.col(451.,116.);
        if arrow.clicked(){
            self.lib.reverse=!self.lib.reverse;self.lib.sort(&self.db,&self.cfg);self.sound("Tap1");
        }else if order.clicked()||key(KeyCode::Tab){
            self.lib.order=(self.lib.order+1)%4;self.lib.sort(&self.db,&self.cfg);self.sound("Tap1");
        }else if self.random_control(random){return true;}
        else if settings.clicked(){self.sound("Tap1");self.open_settings(0);return true;}
        if self.profile(){self.toggle_player_id();}
        if back(){
            self.sound("Tap2");self.load_page(Chapters);return true;
        }
        false
    }
    fn course_bar(&mut self,p:Plate,interactive:bool){
        let area=p.row(456.7,123.5);
        area.fill(a(BLACK,0.83));
        let undo=area.col(0.,99.);
        let opacity=if self.lib.picks.is_empty(){0.48}else{1.};
        icon("UNDO",undo.cx(),undo.cy()-16.,32.,a(WHITE,opacity));
        center("UNDO",undo.cx()-6.,undo.cy()+22.,18.,a(WHITE,opacity));
        if interactive&&(undo.clicked()||key(KeyCode::Backspace)) && self.lib.picks.pop().is_some(){self.sound("Tap2");}
        for (j,text) in ["1st","2nd","3rd"].into_iter().enumerate(){
            let slot=area.col(99.+j as f32*199.7,199.7);
            if let Some(&(i,d))=self.lib.picks.get(j){
                let s=&self.db.songs[i];let chart=&s.charts[d];
                slot.cover(s.art(d),WHITE);
                let badge=slot.row(slot.y+slot.h-34.,34.).col(slot.w-54.,54.);
                badge.fill(diff_color(&chart.difficulty));badge.caption(&level_text(chart),28.,WHITE);
            }else{slot.caption(text,31.,WHITE);}
        }
        let checked=self.lib.picks.contains(&(self.lib.song,self.lib.diff));
        let select=Plate::top(1223.,646.,159.,71.5);
        let enabled=self.lib.picks.len()<3&&!checked;
        select.fill(a(WHITE,if enabled{1.}else{0.70}));
        if checked{
            let x=select.cx();let y=select.cy();
            draw_line(x-20.,y,x-5.,y+13.,2.,INK);
            draw_line(x-5.,y+13.,x+19.,y-13.,2.,INK);
        }else{select.caption("Select",28.,INK);}
        if select.clicked() && enabled{self.add_pick();}
    }
    fn song_search(&mut self,p:Plate)->bool{
        let band=p.row(p.y-53.,51.);
        band.fill(a(BLACK,0.69));
        band.col(0.,5.).fill(CYAN_LIGHT);
        let before=self.lib.search.text.clone();
        let typing=self.lib.search.show(band.col(297.,304.),"搜索曲名、曲师、谱师","搜索本章曲目");
        if before!=self.lib.search.text||!typing&&escape()&&!before.is_empty()&&!self.lib.detail{
            if before==self.lib.search.text{self.lib.search.clear();}
            self.lib.detail=false;
            self.lib.sort(&self.db,&self.cfg);
        }else if typing&&!self.lib.centered(){self.lib.settle(&self.db);}
        let chapter=&self.db.chapters[self.lib.chapter];
        let count=self.lib.list.len();
        let current=if count==0{0}else{self.lib.cursor()+1};
        let filtered=!self.lib.search.text.trim().is_empty();
        let index=format!("{current} / {count}");
        let reserve=text_width(&index,17.).min(97.);
        trimmed(&chapter.name,band.x+20.,band.cy(),22.,244.-reserve,WHITE);
        right(&index,band.x+278.,band.cy()+1.,17.,if filtered{CYAN_LIGHT}else{a(WHITE,0.68)});
        let details=band.col(603.,95.);
        if self.lib.detail||details.hover(){details.fill(a(CYAN_LIGHT,0.18));}
        details.caption(if self.lib.detail{"收起"}else{"详情"},20.,a(WHITE,if count==0{0.38}else{1.}));
        if !typing&&count>0&&details.clicked(){self.toggle_detail();}
        typing||before!=self.lib.search.text
    }

    pub fn songs(&mut self){
        if self.lib.list.is_empty()&&self.lib.search.text.is_empty(){self.lib.sort(&self.db,&self.cfg);}
        let s=&self.db.songs[self.lib.song];
        menu_bg(s.backdrop(self.lib.diff),0.43,self.grid_time(),1.);
        let slide=(1.-ease(self.page_time*3.6))*94.;
        let p=cover_panel().offset(slide,0.);
        let typing=self.song_search(p);
        if self.lib.list.is_empty(){
            if self.lib.preview.take().is_some(){self.audio.stop();}
            p.fill(a(BLACK,0.57));
            center("没有匹配的曲目",p.cx()+11.,p.cy()-48.,34.,WHITE);
            let clear=p.row(p.cy()+15.,61.).col(246.,206.);
            clear.fill(if clear.hover(){WHITE}else{CYAN_LIGHT});
            clear.caption("清除搜索",22.,INK);
            if clear.clicked(){
                self.lib.search.clear();
                self.lib.sort(&self.db,&self.cfg);
            }
            self.toolbar(!typing);
            return;
        }
        if !typing{self.selection_input();self.preview();}
        let tapped=self.draw_list(slide);
        let showing_detail=self.lib.detail;
        self.song_cover(p);
        if !typing&&!showing_detail&&self.art_branch(p){return;}
        self.difficulty(INFO.offset(slide,0.));
        if self.lib.challenge {self.course_bar(p,!typing);}
        else{
            MIRROR.fill(if self.cfg.mirror{a(WHITE,0.81)}else{a(BLACK,0.59)});
            MIRROR.caption("Mirror",20.,if self.cfg.mirror{INK}else{a(WHITE,0.82)});
            if MIRROR.clicked(){self.cfg.mirror=!self.cfg.mirror;}
            let auto=INFO.row(MIRROR.y,MIRROR.h).col(INFO.w-121.,121.);
            if !self.multi.active(){
                auto.fill(if self.lib.auto{CYAN_LIGHT}else{a(BLACK,0.59)});
                auto.caption("Auto",20.,if self.lib.auto{INK}else{a(WHITE,0.82)});
                if auto.clicked(){self.lib.auto=!self.lib.auto;}
            }
            if self.db.chapters[self.lib.chapter].community(){
                let s=&self.db.songs[self.lib.song];
                let c=&s.charts[self.lib.diff];
                let source=if s.chapter==data::CUSTOM{"自定义谱面".to_owned()}else{format!("Phira   #{}",s.id.trim_start_matches("Phira."))};
                fit(&format!("{source}     /     {}    ·    {} Notes",c.format,c.notes),793.,769.,20.,421.,a(WHITE,0.86));
            }
        }
        let enabled=!self.lib.challenge||self.lib.picks.len()==3;
        let scale=1.+0.18*tablet();
        let right_edge=crate::ui::canvas_right();
        let play=Plate::top(right_edge-162.*scale,bottom()-182.7*scale,209.*scale,125.*scale);
        play.fill(a(WHITE,if enabled{if play.hover(){0.92}else{1.}}else{0.39}));
        if self.multi.active(){
            middle(self.room_pick_label(),right_edge-93.*scale,play.cy(),27.*scale,134.*scale,INK);
        }else{play_triangle(right_edge-93.*scale,play.cy(),53.*scale,3.8*scale,BLACK);}
        if self.lib.auto{right("AUTOPLAY",right_edge-52.*scale,bottom()-27.*scale,22.*scale,WHITE);}
        if showing_detail && escape(){return;}
        if self.toolbar(!typing){return;}
        if let Some(i)=tapped{
            self.lib.select(&self.db,i);self.sound("Tap5");
        }
        let enter=key(KeyCode::Space)||key(KeyCode::Enter);
        if enabled && (play.clicked()||enter){self.begin_selection();}
        else if enter{self.add_pick();}
    }
}

#[cfg(test)]
mod tests{
    use super::*;

    #[test]
    fn coloured_marker_is_narrower_than_its_touch_slot(){
        for total in 1..=6 {
            let strip=DifficultyStrip::new(INFO,total as f32);
            for i in 0..total {
                let marker=strip.marker(i as f32);
                let area=strip.hit_area(i,total);
                assert_eq!((marker.w,marker.h),(68.,72.5));
                assert!(area.w>marker.w);
                for dy in [1.,36.25,71.5]{
                    let y=marker.y+dy;
                    assert!(area.contains(vec2(marker.left(y)+1.,y)));
                    assert!(area.contains(vec2(marker.left(y)+marker.w-1.,y)));
                    if i>0{
                        let prev=strip.hit_area(i-1,total);
                        assert!((prev.left(y)+prev.w-area.left(y)).abs()<0.001);
                    }
                }
            }
        }
    }
}
