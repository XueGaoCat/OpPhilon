use super::*;
use chapters::play_triangle;
use motion::COVER_HEIGHT;

const ACTIVE_Y:f32=360.9;
const TOOLBAR:Plate=Plate::top(221.5,8.33,665.,93.33);
const INFO:Plate=Plate::top(688.45,649.1,698.4,65.83);
const MIRROR:Plate=Plate::top(661.5,747.7,113.6,41.67);
pub const fn cover_panel()->Plate{Plate::top(814.,182.6,698.2,COVER_HEIGHT)}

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
    let p=Plate::top(134.9,ACTIVE_Y-60.,585.,120.).offset(offset.x,offset.y);
    let chip=Plate::top(581.6,ACTIVE_Y-65.83,124.6,131.66).offset(offset.x,offset.y);
    let c=&song.charts[d];
    p.fill(a(BLACK,0.57));
    let x=159.+offset.x;
    let y=ACTIVE_Y+offset.y;
    trimmed(&song.title,x,y-15.,48.,382.,WHITE);
    trimmed(&song.composer,x,y+31.5,24.,369.,WHITE);
    chip.shadow(15.,0.45);
    chip.fill(WHITE);
    center(&level_text(c),chip.cx()+2.,y-8.,58.,INK);
    middle(&c.short_name().replace("_Error","?"),chip.cx()+2.,y+28.,20.,98.,INK);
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

fn labelled_arrow(x:f32,y:f32,down:bool){
    let sign=if down{1.}else{-1.};
    draw_line(x,y-8.*sign,x,y+9.*sign,1.7,WHITE);
    draw_line(x,y+9.*sign,x-5.,y+3.*sign,1.7,WHITE);
    for j in 0..3{
        let yy=y-7.+j as f32*7.;
        draw_line(x+4.,yy,x+16.+j as f32*2.,yy,1.4,WHITE);
    }
}
impl App{
    fn draw_row(&self,index:usize,panel:Plate,level:&str){
        let track=&self.db.songs[self.lib.list[index]];
        let x=panel.x+45.;
        let y=panel.cy();
        let text_x=x.max(27.);
        trimmed(&track.title,text_x,y,30.,(x+348.-text_x).max(130.),WHITE);
        if let Some(dx)=track.charts.iter().position(|c|c.key_name()==level)
            .or_else(||track.charts.iter().position(|c|c.difficulty==level||c.short_name()==level)){
            let b=self.cfg.best(track,dx);
            if b.total>0{rank(b,x+367.,y,57.);}
            center(&level_text(&track.charts[dx]),x+446.,y,44.,WHITE);
        }
    }
    fn draw_list(&mut self,slide:f32)->Option<usize>{
        let lib=&self.lib;
        let song=&self.db.songs[lib.song];
        let level=song.charts[lib.diff].key_name();
        let pos=lib.scroll.pos/LIST_STEP;
        let chosen=lib.cursor();
        let mut tapped=None;
        // The cover and selected ribbon stay centred. Extend the same 15°
        // lane both ways on taller screens, including the rows under the bar.
        let lane=Plate::top(225.-slide,0.,563.,H);
        let (y0,y1)=(top(),bottom());
        lane.row(y0,y1-y0).fill(a(BLACK,0.17));
        // The list is masked behind a fixed ribbon, keeping the title steady
        // even if a fling advances several songs within one refresh.
        for above in [true,false] {
            let (visible,origin)=if above{(y0..ACTIVE_Y-60.,ACTIVE_Y-18.33)}
                else{(ACTIVE_Y+60. ..y1,ACTIVE_Y+18.33)};
            clip_rows(visible.start,visible.end,||{
                let first=(pos+(visible.start-origin)/LIST_STEP-0.5).ceil().max(0.) as usize;
                let end=(pos+(visible.end-origin)/LIST_STEP+0.5).ceil().max(0.) as usize;
                for j in first..end.min(lib.list.len()){
                    let d=j as f32-pos;
                    if j==chosen&&d.abs()<0.24 {continue;}
                    let y=origin+LIST_STEP*d;
                    let row=lane.row(y-LIST_STEP/2.,LIST_STEP);
                    let inside=|p:Vec2| p.y>y0+105. && visible.contains(&p.y) && row.contains(p);
                    if !self.gallery && inside(mouse()){row.fill(a(WHITE,0.056));}
                    self.draw_row(j,row,level);
                    if activated(inside){tapped=Some(j);}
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
        if lib.scroll.moving() && lib.list.len()>1{
            let u=(lib.scroll.pos/LIST_STEP).clamp(0.,(lib.list.len()-1) as f32);
            let start=u.floor() as usize;
            for i in start..=(start+1).min(lib.list.len()-1){
                let s=&self.db.songs[lib.list[i]];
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
        let width_at=|k:f32| if k<=2.{95.+(k-1.)*84.}
            else if k<=3.{179.+(k-2.)*91.8}
            else{270.8+(k-3.)*57.2};
        let step=if grow<=3.{96.}else{96.+(83.25-96.)*(grow-3.)};
        let group=p.col(0.,width_at(grow));
        p.fill(a(BLACK,0.29));
        group.fill(WHITE);
        let slot=|i:f32|group.cx()+(i-(grow-1.)*0.5)*step;
        let mut change=None;
        let badge=self.lib.badge.pos.clamp(0.,(grow-1.).max(0.));
        for (i,chart) in s.charts.iter().take(n).enumerate(){
            let x=slot(i as f32);
            let vis=(grow-i as f32).clamp(0.,1.);
            if vis<=0.01{continue;}
            center(&level_text(chart),x,group.cy()-6.3,31.,a(INK,vis));
            middle(&chart.difficulty,x,group.cy()+14.5,15.,69.,a(INK,vis));
            let left=if i==0{group.x}else{x-step/2.};
            let right=if i+1==n{group.x+group.w}else{x+step/2.};
            let area=Plate::new(left,group.cy()-36.25,right-left,72.5);
            if area.clicked(){change=Some(i);}
        }
        if current<n{
            // The selected row and score update immediately. The moving badge
            // keeps its own label and interpolated level above the white strip.
            let chip=Plate::new(slot(badge)-34.,group.cy()-36.25,68.,72.5);
            let prev=self.lib.previous_diff.and_then(|i|s.charts.get(i)).filter(|_|self.lib.badge.moving());
            let progress=self.lib.previous_diff.map(|i|1.-(current as f32-badge).abs()/(current.abs_diff(i).max(1) as f32))
                .unwrap_or(1.).clamp(0.,1.);
            let to=diff_color(&c.difficulty);
            let from=prev.map(|k|diff_color(&k.difficulty)).unwrap_or(to);
            let color=Color::new(from.r+(to.r-from.r)*progress,from.g+(to.g-from.g)*progress,from.b+(to.b-from.b)*progress,1.);
            let value=if let Some(k)=prev {
                (k.level.floor()+(c.level.floor()-k.level.floor())*progress).round().to_string()
            }else{level_text(c)};
            chip.shadow(17.,0.64);
            chip.fill(color);
            center(&value,chip.cx(),chip.cy()-6.3,31.,WHITE);
            middle(&c.difficulty,chip.cx(),chip.cy()+14.5,15.,60.,WHITE);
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
    fn toolbar(&mut self)->bool{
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
        if skins.clicked()||key(KeyCode::K){self.sound("Tap1");self.open_skins();return true;}
        let arrow=bar.col(0.,56.);
        let chapter=&self.db.chapters[self.lib.chapter];
        let order=bar.col(56.,if chapter.community(){128.}else{242.});
        if chapter.community(){
            let custom=chapter.image==data::CUSTOM;
            let online=bar.col(184.,148.);
            online.fill(a(CYAN_LIGHT,if online.hover(){0.25}else{0.11}));
            workshop::download_symbol(online.cx(),online.cy()-12.,0.8,CYAN_LIGHT);
            center(if custom{"导入谱面"}else{"在线谱面"},online.cx()-5.,online.cy()+20.,17.,WHITE);
            if online.clicked()||key(if custom{KeyCode::I}else{KeyCode::P}){
                if custom{self.pick_charts();}else{self.sound("Tap1");self.open_phira();}
                return true;
            }
        }
        let random=bar.col(334.,117.);
        let settings=bar.col(451.,116.);
        if arrow.clicked(){
            self.lib.reverse=!self.lib.reverse;self.lib.sort(&self.db,&self.cfg);self.sound("Tap1");
        }else if order.clicked()||key(KeyCode::Tab){
            self.lib.order=(self.lib.order+1)%4;self.lib.sort(&self.db,&self.cfg);self.sound("Tap1");
        }else if random.clicked(){self.random();}
        else if settings.clicked(){self.sound("Tap1");self.open_settings(0);return true;}
        if self.profile(){self.toggle_player_id();}
        if back(){
            self.sound("Tap2");self.load_page(Chapters);return true;
        }
        false
    }
    fn course_bar(&mut self,p:Plate){
        let area=p.row(456.7,123.5);
        area.fill(a(BLACK,0.83));
        let undo=area.col(0.,99.);
        let opacity=if self.lib.picks.is_empty(){0.48}else{1.};
        icon("UNDO",undo.cx(),undo.cy()-16.,32.,a(WHITE,opacity));
        center("UNDO",undo.cx()-6.,undo.cy()+22.,18.,a(WHITE,opacity));
        if (undo.clicked()||key(KeyCode::Backspace)) && self.lib.picks.pop().is_some(){self.sound("Tap2");}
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
    pub fn songs(&mut self){
        if self.lib.list.is_empty(){self.lib.sort(&self.db,&self.cfg);}
        self.selection_input();
        self.preview();
        let s=&self.db.songs[self.lib.song];
        menu_bg(s.backdrop(self.lib.diff),0.43,self.grid_time(),1.);
        let slide=(1.-ease(self.page_time*3.6))*94.;
        let p=cover_panel().offset(slide,0.);
        let tapped=self.draw_list(slide);
        let showing_detail=self.lib.detail;
        self.song_cover(p);
        self.difficulty(INFO.offset(slide,0.));
        if self.lib.challenge {self.course_bar(p);}
        else{
            MIRROR.fill(if self.cfg.mirror{a(WHITE,0.81)}else{a(BLACK,0.59)});
            MIRROR.caption("Mirror",20.,if self.cfg.mirror{INK}else{a(WHITE,0.82)});
            if MIRROR.clicked(){self.cfg.mirror=!self.cfg.mirror;}
            if self.db.chapters[self.lib.chapter].community(){
                let s=&self.db.songs[self.lib.song];
                let c=&s.charts[self.lib.diff];
                let source=if s.chapter==data::CUSTOM{"自定义谱面".to_owned()}else{format!("Phira   #{}",s.id.trim_start_matches("Phira."))};
                fit(&format!("{source}     /     {}    ·    {} Notes",c.format,c.notes),793.,769.,20.,443.,a(WHITE,0.86));
            }
        }
        let enabled=!self.lib.challenge||self.lib.picks.len()==3;
        let scale=1.+0.18*tablet();
        let right_edge=crate::ui::canvas_right();
        let play=Plate::top(right_edge-162.*scale,bottom()-182.7*scale,209.*scale,125.*scale);
        play.fill(a(WHITE,if enabled{if play.hover(){0.92}else{1.}}else{0.39}));
        play_triangle(right_edge-93.*scale,play.cy(),53.*scale,3.8*scale,BLACK);
        if self.lib.auto{right("AUTOPLAY",right_edge-52.*scale,bottom()-27.*scale,22.*scale,WHITE);}
        if showing_detail && escape(){return;}
        if self.toolbar(){return;}
        if let Some(i)=tapped{
            self.lib.select(&self.db,i);self.sound("Tap5");
        }
        let enter=key(KeyCode::Space)||key(KeyCode::Enter);
        if enabled && (play.clicked()||enter){self.begin_selection();}
        else if enter{self.add_pick();}
    }
}
