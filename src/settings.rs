use super::*;
use saturn::wrap;
use motion::Scroll;

#[derive(Default)]
pub struct Settings {
    pub tab:usize, pub sub:usize, pub page:usize, pub scroll:f32, pub calibrate:bool,
    pub edit:String,pub test:bool,pub filter:usize, pub options:Scroll,
    pub handle:Option<usize>,pub tab_from:Option<usize>,pub tab_start:f32,
    pub last_phase:Option<f32>,pub editing:Option<Profile>,
    pub(super) calibration_marks:Vec<(f32,f32)>,
}
const Y_POS:[f32;6]=[238.5,446.9,634.4,926.,1113.5,1301.];
const LAST:f32=929.;
/// Settings tab pages slide sideways together: the old page leaves in the
/// direction of travel while the new one arrives from the opposite side.
/// Measured on device: ~0.47 s, ease-out, about 575 logical pixels of travel.
const TAB_TRAVEL:f32=575.;
fn tab_width(i:usize)->f32{if i==1{214.}else{135.}}
fn tab_open(i:usize)->f32{if i==0{0.}else{1.}}
fn page_ease(elapsed:f32)->f32{
    let u=((elapsed-0.03)/0.44).clamp(0.,1.);
    1.-(1.-u).powi(3)
}
// The 1280×958 recording has a slightly faster white tab than the board.
// Sample their positions relative to frame 5, retaining the wide animation.
fn tab_progress(elapsed:f32,k:f32)->(f32,f32){
    let wide=page_ease(elapsed);
    if k<=0.{return (wide,wide);}
    const KEYS:[(f32,f32,f32);12]=[
        (0.,0.,0.),(0.033,0.065,0.031),(0.068,0.163,0.138),
        (0.103,0.317,0.312),(0.137,0.529,0.554),(0.172,0.681,0.719),
        (0.207,0.770,0.808),(0.258,0.857,0.887),(0.327,0.922,0.948),
        (0.397,0.963,0.978),(0.500,0.996,1.),(0.586,1.,1.)
    ];
    let i=KEYS.partition_point(|v|v.0<elapsed).clamp(1,KEYS.len()-1);
    let (start,a,b)=KEYS[i-1];
    let (end,c,d)=KEYS[i];
    let t=((elapsed-start)/(end-start)).clamp(0.,1.);
    (wide+(a+(c-a)*t-wide)*k,wide+(b+(d-b)*t-wide)*k)
}

#[derive(Clone,Copy)]
struct OptionsLayout { k:f32, height:f32 }
impl OptionsLayout {
    fn screen()->Self{Self{k:tablet(),height:bottom().min(H+300.)}}
    fn edge(self,open:f32)->f32{
        let play=983.-120.*self.k;
        play+(W-193.*self.k-play)*open
    }
    fn bottom(self)->f32{self.height-53.}
    fn limit(self)->f32{(LAST-(self.height-H)).max(0.)}
    fn track(self,y:f32)->Plate{
        Plate::new(307.+4.*self.k-slant(y),y-17.,618.-130.*self.k,34.)
    }
    fn handle(self,i:usize,y:f32)->Plate{
        let p=self.track(y).row(y-24.,48.);
        let inset=if i==0{54.}else{0.};
        p.col(inset,p.w-2.*inset)
    }
    fn visible(self,y:f32)->bool{(135.0..self.bottom()).contains(&y)}
    fn preview_edge(self,y:f32)->f32{self.edge(0.)+1.-slant(y)}
    fn tap_y(self,phase:f32)->f32{self.height*0.8+(phase-1.)*(720.-66.*self.k)}
}
// Snapshot the note's phase on pointer down. The mark stays at that height
// during its animation even if the song loops or the offset is adjusted.
fn calibration_mark(age:f32)->(f32,f32){
    let spread=1.-(1.-age/0.15).clamp(0.,1.).powi(3);
    let opacity=((0.68-age)/0.34).clamp(0.,1.);
    (spread,opacity)
}
const CAPTIONS:[&str;6]=["谱面延时","按键缩放","背景亮度","音乐音量","界面音效音量","打击音效音量"];
const TAB_NAMES:[&str;3]=["游玩","账号与统计","其他"];
const TAB_CENTER:[f32;3]=[336.,529.,722.5];

fn platform_name()->&'static str {
    match std::env::consts::OS {
        "windows"=>"Windows","android"=>"Android","ios"=>"iOS",
        "macos"=>"macOS","linux"=>"Linux","freebsd"=>"FreeBSD",
        other=>other,
    }
}

fn render_slider(p:&mut Profile,i:usize,y:f32,captured:bool,layout:OptionsLayout){
    let bar=layout.track(y);
    let handle=layout.handle(i,y);
    let mut value=match i{
        0=>(p.offset+500.)/1000.,1=>(p.scale-0.6)/0.8,2=>(1.-p.dim)/0.9,
        3=>p.music,4=>p.effects,_=>p.hits,
    }.clamp(0.,1.);
    if captured&&(down()||released()){
        let x=mouse().x-handle.left(y);
        let margin=26.+5.5*layout.k;
        value=((x-margin)/(handle.w-2.*margin)).clamp(0.,1.);
        let normal=(value*100.).round()/100.;
        match i {
            0=>p.offset=(value*1000.-500.).round(),
            1=>p.scale=(60.+value*80.).round()/100.,
            2=>p.dim=1.-(value*90.).round()/100.,
            3=>p.music=normal,4=>p.effects=normal,_=>p.hits=normal,
        }
    }
    bar.fill(a(BLACK,0.22));
    label(CAPTIONS[i],bar.x+17.+4.*layout.k,y-63.,32.,WHITE);
    if i==0{
        for (dx,text,sign) in [(0.,"-",-1.),(bar.w-47.,"+",1.)]{
            let b=bar.row(y-21.,42.).col(dx,47.);
            b.fill(WHITE);b.caption(text,27.,INK);
            if activated(|point|layout.visible(point.y)&&b.contains(point)){p.offset=(p.offset+sign).clamp(-500.,500.);}
        }
        right(&format!("{:.0}ms",p.offset),bar.x+bar.w-1.,y-63.,31.,WHITE);
        right("*请调节至第三拍的声音与按键音恰好重合的状态",bar.x+bar.w-14.,y+63.,17.,WHITE);
    }else{
        let edge=bar.row(y-21.,42.);
        edge.col(-3.,5.).fill(WHITE);edge.col(bar.w-2.,5.).fill(WHITE);
        if captured {right(&format!("{}%",match i{1=>(p.scale*100.).round() as i32,2=>((1.-p.dim)*100.).round() as i32,_=>(value*100.).round() as i32}),bar.x+bar.w-2.,y-63.,28.,WHITE);}
    }
    let body=Plate::new(handle.x+8.+(handle.w-63.)*value,y-21.,47.,42.);
    body.fill(if captured{CYAN_LIGHT}else{WHITE});
}
thread_local! {
    // Each switch keeps its own 0..1 handle position so toggles glide instead
    // of teleporting. Keyed by the caption literal, which is unique per row.
    static SWITCH_POS: std::cell::RefCell<std::collections::HashMap<&'static str,f32>>
        = std::cell::RefCell::new(std::collections::HashMap::new());
}
fn switch_pos(name:&'static str,target:f32)->f32{
    SWITCH_POS.with(|bank|{
        let mut bank=bank.borrow_mut();
        let pos=bank.entry(name).or_insert(target);
        if (*pos-target).abs()>0.004{
            let k=16.;
            *pos+=(target-*pos)*(1.-(-get_frame_time().min(0.08)*k).exp());
            if (*pos-target).abs()<0.008{*pos=target;}
        }else{*pos=target;}
        *pos
    })
}
fn lerp_color(a:Color,b:Color,t:f32)->Color{
    let t=t.clamp(0.,1.);
    Color::new(a.r+(b.r-a.r)*t,a.g+(b.g-a.g)*t,a.b+(b.b-a.b)*t,a.a+(b.a-a.a)*t)
}
fn switch_at(name:&'static str,y:f32,value:&mut bool,layout:OptionsLayout)->bool{
    let row=layout.track(y);
    let left=row.x;
    label(name,left,y,32.,WHITE);
    let bar=row.col(row.w-104.,101.);
    bar.fill(a(BLACK,0.25));
    let pos=switch_pos(name,if *value{1.}else{0.});
    let track_fill=lerp_color(Color::new(0.,0.,0.,0.25),CYAN_LIGHT.with_alpha(0.20),pos);
    bar.fill(track_fill);
    let x=bar.x+pos*53.;
    let thumb=Plate::new(x,y-21.,47.,42.);
    // The thumb brightens slightly toward cyan while travelling, then settles
    // back to white once the target state is reached.
    let travel=((pos-0.5).abs()*2.).clamp(0.,1.);
    let settled=if (*value as u8 as f32-pos).abs()<0.02 {1.}else{0.};
    thumb.fill(lerp_color(Color::new(1.,1.,1.,1.),CYAN_LIGHT,travel*(1.-settled)));
    if pos>0.03{
        let ink=ui::fade(a(WHITE,pos.min(1.)));
        draw_line(bar.x+13.,y,bar.x+19.,y+6.,1.6,ink);
        draw_line(bar.x+19.,y+6.,bar.x+32.,y-7.,1.6,ink);
    }
    let hit=bar.row(y-26.,52.);
    if activated(|point|layout.visible(point.y)&&hit.contains(point)){*value=!*value;return true;}
    false
}
fn go_arrow(x:f32,y:f32)->bool{
    let p=Plate::new(x-32.,y-20.8,64.,41.6);
    p.fill(if p.hover(){CYAN_LIGHT}else{WHITE});
    let ink=ui::fade(INK);
    draw_line(x-9.,y,x+10.,y,1.7,ink);
    draw_line(x,y-10.,x+10.,y,1.7,ink);
    draw_line(x,y+10.,x+10.,y,1.7,ink);
    p.clicked()
}
impl App{
    fn switch_tab(&mut self,tab:usize){
        if self.settings.tab==tab{return;}
        if self.settings.editing.take().is_some(){self.save();}
        let old=self.settings.tab;
        let s=&mut self.settings;
        s.handle=None;
        s.tab_from=Some(old);
        s.tab_start=self.page_time;
        s.tab=tab;
        if tab==0||s.calibrate{
            self.audio.bgm(if tab==0{"Calibration"}else{"ChapterSelect0"});
            s.last_phase=None;
            s.calibration_marks.clear();
        }
        s.calibrate=tab==0;
        self.sound("Tap1");
    }
    fn tab_page(&mut self,tab:usize){
        match tab{
            0=>self.play_settings(),
            1=>self.settings_player(),
            _=>self.others(),
        }
    }
    /// Apply a mobile native prompt result before drawing the settings page.
    pub(super) fn poll_mobile_settings(&mut self){
        if !crate::mobile::available()||!matches!(self.settings.sub,3|4){return;}
        if let Some(result)=crate::mobile::poll_text_input(){
            let name=self.settings.sub==3;
            if let crate::mobile::TextResult::Text(text)=result{
                let text=text.chars().take(if name{16}else{56}).collect::<String>();
                let value=text.trim();
                if name&&!value.is_empty(){self.cfg.name=value.to_owned();}
                else if !name{self.cfg.bio=value.to_owned();}
            }
            self.settings.sub=0;
        }
    }
    pub fn settings_screen(&mut self){
        self.poll_mobile_settings();
        let background=&self.db.songs[self.cfg.background];
        let blur=format!("~{}",background.blur);
        let tab=self.settings.tab;
        let layout=OptionsLayout::screen();
        let k=layout.k;
        // Tab transition: 0..1 over ~0.47 s; pages travel in opposite
        // directions, the dark board follows, the white tab stretches.
        let mut p=1.;
        let mut highlight=1.;
        let mut from=tab;
        let mut elapsed=9.;
        if let Some(f)=self.settings.tab_from{
            elapsed=self.page_time-self.settings.tab_start;
            if elapsed>=0.47+0.116*k {self.settings.tab_from=None;}
            else {from=f;(p,highlight)=tab_progress(elapsed,k);}
        }
        let dim=|i:usize|if i==0{self.cfg.dim.clamp(0.15,0.94)}else{0.43};
        let dim_from=dim(from);
        let dim_to=dim(tab);
        bg(&blur,if p>=1.{dim_to}else{dim_from+(dim_to-dim_from)*p});
        let open=f32::from(tab_open(from))+(f32::from(tab_open(tab))-f32::from(tab_open(from)))*p;
        let edge=layout.edge(open);
        let left=bounds().x-32.+306.*open*(1.-k);
        let panel=Plate::top(left,0.,edge-left,layout.height);
        panel.fill(a(BLACK,0.35));
        if self.settings.sub>0{
            self.settings_modal();
            if back(){self.sound("Tap2");self.settings.sub=0;}
            return;
        }
        let tvis=from as f32+(tab as f32-from as f32)*highlight;
        let header=Plate::new(257.,21.,edge-259.,66.66);
        header.fill(a(BLACK,0.52));
        let lw=tab_width(from)+(tab_width(tab)-tab_width(from))*highlight;
        let l0=TAB_CENTER[from]-tab_width(from)/2.;
        let l1=TAB_CENTER[tab]-tab_width(tab)/2.;
        Plate::new(l0+(l1-l0)*highlight,8.33,lw,93.33).fill(WHITE);
        let mut next_tab=None;
        for (i,n) in TAB_NAMES.iter().enumerate(){
            let button=Plate::new(TAB_CENTER[i]-if i==1{108.}else{68.},10.,if i==1{216.}else{136.},89.);
            let active=(i as f32-tvis).abs()<0.43;
            button.caption(n,if active{27.}else{22.},if active{INK}else{WHITE});
            if self.settings.tab_from.is_none() && (button.clicked()||key([KeyCode::Key1,KeyCode::Key2,KeyCode::Key3][i])){
                next_tab=Some(i);
            }
        }
        if self.settings.tab_from.is_none()||p>=1.{
            self.tab_page(tab);
        }else{
            let dir=if tab>from{1.}else{-1.};
            let old_alpha=(1.-(elapsed/0.17).clamp(0.,1.)).powi(3);
            let new_alpha=1.-(1.-((elapsed-0.025)/0.44).clamp(0.,1.)).powi(3);
            // The leaving page drifts right (or left) more gently than the
            // arriving one, as measured on device (~0.68 of the travel).
            let travel=TAB_TRAVEL-31.*k;
            let shift=travel*(0.68+0.32*k)*dir*p;
            if k>0.&&pressed(){cancel_pointer();}
            ui::shifted(vec2(shift,0.),||ui::with_alpha(old_alpha,||self.tab_page(from)));
            ui::shifted(vec2(travel*dir*(p-1.),0.),||ui::with_alpha(new_alpha,||self.tab_page(tab)));
        }
        // load_page captures the framebuffer. Finish both pages, the header
        // and the corner button before starting the exit transition.
        if back(){
            if let Some(prior)=self.settings.editing.take(){self.cfg=prior;return;}
            self.sound("Tap2");
            self.settings.calibrate=false;self.save();self.load_page(self.return_to);
        }else if let Some(tab)=next_tab{
            self.switch_tab(tab);
        }
    }
    fn play_settings(&mut self){
        let layout=OptionsLayout::screen();
        let limit=layout.limit();
        let interactive=layout.k==0.||self.settings.tab_from.is_none();
        let dt=get_frame_time().min(0.08);
        let sc=&mut self.settings.options;
        if !sc.tracking && sc.target()>limit {sc.to(limit);}
        let active=pointer_start();
        if interactive && pressed() && layout.visible(active.y) && active.x<layout.preview_edge(active.y){
            self.settings.handle=Y_POS.iter().enumerate().position(|(i,y)|layout.handle(i,*y-sc.pos).contains(active));
            if self.settings.handle.is_none(){sc.start();}
        }
        if sc.tracking{
            if drag().y!=0.||down(){sc.drag(-drag().y,dt,limit);}
            if released()||!down(){sc.release(limit,0.27,0.);}
        }
        let step=step();
        if interactive&&step!=0&&!sc.tracking&&self.settings.handle.is_none(){
            sc.to((sc.target()+step as f32*124.).clamp(0.,limit));
        }
        if key(KeyCode::Home){sc.to(0.);}
        if key(KeyCode::End){sc.to(limit);}
        sc.tick(dt);
        let scroll=sc.pos;
        let clock=self.audio.pos().unwrap_or(self.page_time)-self.cfg.offset/1000.;
        let phase=clock.rem_euclid(2.);
        let crossed=self.settings.last_phase.is_some_and(|p|p<1.&&phase>=1.);
        self.settings.last_phase=Some(phase);
        let fx=self.cfg.effects;
        let p=&mut self.cfg;
        let captured=self.settings.handle;
        let mut toggled=false;
        let mut edit_area=false;
        clip_rows(135.,layout.bottom(),||{
            for (i,y) in Y_POS.iter().enumerate(){
                let y=y-scroll;
                if (40.0..layout.bottom()+99.).contains(&y) || captured==Some(i){
                    render_slider(p,i,y,captured==Some(i),layout);
                }
            }
            let y=Y_POS[1]-scroll;
            if layout.visible(y-63.) && captured!=Some(1){
                let track=layout.track(y);
                let button=track.row(y-87.,48.).col(track.w-180.,180.);
                button.fill(if button.hover(){CYAN_LIGHT}else{WHITE});
                button.caption("谱面安全区",22.,INK);
                edit_area=self.settings.tab_from.is_none() && captured.is_none()
                    && activated(|p|layout.visible(p.y)&&button.contains(p));
            }
            toggled|=switch_at("开启打击音效",759.5-scroll,&mut p.hit_enabled,layout);
            toggled|=switch_at("开启多押辅助",1426.-scroll,&mut p.highlight,layout);
            toggled|=switch_at("开启FC/AP指示器",1551.-scroll,&mut p.fc_indicator,layout);
            toggled|=switch_at("低分辨率模式",1676.-scroll,&mut p.low_res,layout);
        });
        if edit_area{self.open_safe_area();return;}
        if toggled{self.audio.fx("Tap1",fx);}
        if released()||!down(){self.settings.handle=None;}
        let line=layout.height*0.8;
        let x=layout.preview_edge(line);
        let b=bounds();
        let center_x=b.x+b.w*0.75;
        let color=if p.fc_indicator{color_u8!(255,248,169,255)}else{WHITE};
        draw_line(x,line,b.x+b.w,line,6.+layout.k,ui::fade(color));
        let y=layout.tap_y(phase);
        let marks=&mut self.settings.calibration_marks;
        let now=self.page_time;
        marks.retain(|&(start,_)|(0.0..0.68).contains(&(now-start)));
        if pressed() && self.settings.tab==0 && self.settings.tab_from.is_none()
            && b.contains(active) && active.x>=layout.preview_edge(active.y)
            && (b.y..=b.y+b.h).contains(&y)
        {
            marks.push((now,phase));
        }
        for &(start,frozen) in marks.iter(){
            let (spread,alpha)=calibration_mark(now-start);
            let y=layout.tap_y(frozen);
            let half=play::CALIBRATION_NOTE_WIDTH*p.scale*0.5;
            let reach=half+(b.w-half)*spread;
            draw_line((center_x-reach).max(layout.preview_edge(y)),y,
                (center_x+reach).min(b.x+b.w),y,6.+layout.k,ui::fade(a(WHITE,alpha)));
        }
        if crossed&&p.hit_enabled{self.audio.fx("CalibrationHit",p.hits);}
        let width=play::CALIBRATION_NOTE_WIDTH*p.scale;
        if phase<1. {
            icon("Tap2",center_x,y,width,WHITE);
        }else if p.fx {
            p.hit_style.draw(vec2(center_x,line),width,phase-1.,true,(clock/2.).floor().to_bits());
        }
    }
    fn settings_player(&mut self){
        let editing=self.settings.editing.is_some();
        let p=&self.cfg;
        let s=&self.db.songs[p.background];
        let panel=Plate::top(230.,201.,1276.,382.);
        label("玩家信息",284.,167.,26.,WHITE);
        let edit_button=Plate::new(1370.,150.,98.,33.);
        edit_button.fill(WHITE);
        edit_button.caption(if editing{"完成"}else{"编辑"},21.,INK);
        if edit_button.clicked(){
            if editing{self.settings.editing=None;self.save();}
            else{self.settings.editing=Some(self.cfg.clone());}
            self.sound("Tap1");return;
        }
        panel.cover(&s.cover,WHITE);
        let left=panel.col(0.,638.);
        left.cover(&format!("~{}",s.blur),WHITE);left.fill(a(BLACK,0.60));
        let name=left.row(236.,96.);
        name.fill(a(BLACK,0.89));
        let pic=name.col(0.,124.).row(232.,104.);
        pic.cover(&self.db.avatars[p.avatar],WHITE);
        fit(&p.name,378.,284.,40.,333.,WHITE);
        let rks=name.row(299.,28.).col(515.,94.);
        rks.fill(WHITE);rks.caption(&format!("{:.2}",self.rks),22.,INK);
        if p.challenge>0{center(&p.challenge_level.to_string(),785.,266.,27.,SUN);}
        let bio=if editing&&p.bio.is_empty(){"点击编辑个人简介"}else{&p.bio};
        for (n,line) in wrap(bio,43).iter().take(4).enumerate(){
            fit(line,231.-n as f32*9.,384.+n as f32*37.,23.,485.,WHITE);
        }
        let diff=library::STANDARD[self.settings.filter%4];
        let c=library::counts(&self.db,p,&self.db.chapters[0].members,Some(diff));
        let table=Plate::new(866.,497.,524.,58.);
        table.fill(a(BLACK,0.58));
        let level=Plate::new(815.,490.,102.,70.);
        level.fill(WHITE);level.caption(diff,39.,INK);
        for (i,text) in ["Cleared","Full Combo","Phi"].iter().enumerate(){
            let x=1000.+i as f32*153.;
            right(&c[i+1].to_string(),x+4.,515.,30.,WHITE);
            label(&format!("/{}",c[0]),x+5.,519.,15.,WHITE);
            center(text,x,544.,14.,WHITE);
        }
        if level.clicked(){self.settings.filter=(self.settings.filter+1)%4;self.sound("Tap1");}
        if editing{
            let buttons=[("选择头像",1usize),("选择背景",2),("修改昵称",3),("个人简介",4)];
            let mut edit=0;
            for (j,(title,id)) in buttons.iter().enumerate(){
                if button(title,158.+j as f32*300.,656.,255.,73.,false){edit=*id;}
            }
            if pic.clicked(){edit=1;}
            if name.clicked(){edit=3;}
            if left.clicked(){edit=4;}
            if panel.clicked(){edit=2;}
            if edit!=0{
                self.settings.sub=edit;self.settings.page=if edit==1{self.cfg.avatar/24}else{self.cfg.background/12};
                self.settings.edit=if edit==3{self.cfg.name.clone()}else{self.cfg.bio.clone()};
                clear_input_queue();self.sound("Tap1");
                if crate::mobile::available()&&matches!(edit,3|4){
                    crate::mobile::begin_text_input(
                        if edit==3{"修改昵称"}else{"个人简介"},
                        &self.settings.edit,
                        if edit==3{16}else{56},
                        false,
                    );
                }
            }
            center("点击完成保存修改，返回可取消本次编辑",729.,795.,23.,WHITE);
        }else{
            label("ID   LOCAL",193.,651.,21.,WHITE);
            label(&format!("游玩次数    {}",self.cfg.plays),184.,684.,21.,WHITE);
            label("本地存档",830.,666.,27.,WHITE);
            label("自动保存",171.,750.,26.,WHITE);
            label("已开启",541.,750.,21.,WHITE);
            label("立即保存",807.,750.,27.,WHITE);
            if go_arrow(1271.,666.){self.settings.sub=6;}
            if go_arrow(1248.,750.){self.notice("已写入本地存档");self.save();}
        }
    }
    fn others(&mut self){
        icon("Phigros",601.,276.,361.,WHITE);
        draw_line(846.,234.,846.,318.,1.,a(WHITE,0.23));
        label("Version   4.1.0",910.,257.,21.,a(WHITE,0.62));
        label(&format!("Device   {}",platform_name()),910.,301.,21.,a(WHITE,0.62));
        for (j,k) in ["音频问题疑难解答","观看教学","关于我们","开源许可证","隐私说明","本地数据"].iter().enumerate(){
            let row=(j%3) as f32;
            let y=531.+row*83.33;
            let x=229.+(j/3) as f32*637.-slant(row*83.33);
            label(k,x,y,28.,WHITE);
            if go_arrow(x+434.,y){
                self.sound("Tap1");
                match j{
                    0=>self.go(Fix),1=>self.tutorial(),2=>self.go(Credits),
                    3=>{self.settings.sub=5;self.settings.scroll=0.;}
                    4=>self.settings.sub=7,_=>self.settings.sub=6,
                }
                return;
            }
        }
        let more=Plate::new(103.,835.,183.,46.);
        more.fill(a(BLACK,0.44));more.caption("本地选项",21.,WHITE);
        if more.clicked(){self.settings.sub=8;}
        let pack=Plate::new(300.,835.,183.,46.);
        pack.fill(if pack.hover(){a(WHITE,0.18)}else{a(BLACK,0.44)});
        pack.caption("资源包",21.,WHITE);
        if pack.clicked(){self.sound("Tap1");self.choose_packs();return;}
        let skins=Plate::new(497.,835.,183.,46.);
        skins.fill(if skins.hover(){a(WHITE,0.18)}else{a(BLACK,0.44)});
        skins.caption("材质包",21.,WHITE);
        if skins.clicked(){self.open_skins();return;}
        let font=Plate::new(694.,835.,183.,46.);
        font.fill(if font.hover(){a(WHITE,0.18)}else{a(BLACK,0.44)});
        font.caption("字体",21.,WHITE);
        if font.clicked(){self.open_fonts();return;}
        middle("©2019–2026 Pigeon Games, All rights Reserved.",1099.,854.,17.,392.,a(WHITE,0.60));
    }

    fn settings_modal(&mut self){
        let section=self.settings.sub;
        if section==8{
            Plate::new(212.,110.,1176.,680.).fill(a(INK,0.95));
            title("本地选项",367.,187.,42.,650.,WHITE);
            label("启动界面",350.,291.,27.,WHITE);
            for i in 2..=4{
                if button(&format!("{i}.0"),569.+(i-2) as f32*181.,256.,153.,62.,self.cfg.splash==i){self.cfg.splash=i;}
            }
            for (i,(label,on)) in [("打击特效",self.cfg.fx),("显示准确率",self.cfg.show_acc),("曲目信息",self.cfg.show_info)].iter().enumerate(){
                if button(label,320.+i as f32*295.,388.,254.,67.,*on){match i{0=>self.cfg.fx=!*on,1=>self.cfg.show_acc=!*on,_=>self.cfg.show_info=!*on}}
            }
            let classic=self.cfg.hit_style==play::HitStyle::Classic;
            if button(if classic{"特效样式    经典"}else{"特效样式    方框"},295.,477.,300.,58.,false){
                self.cfg.hit_style=if classic{play::HitStyle::Square}else{play::HitStyle::Classic};
                self.sound("Tap1");
            }
            if self.cfg.fx {
                self.cfg.hit_style.draw(vec2(784.,509.),74.,self.page_time.rem_euclid(0.9),true,81);
                self.cfg.hit_style.draw(vec2(978.,509.),74.,self.page_time.rem_euclid(0.9),false,19);
            }
            if button("返回标题",275.,583.,263.,69.,false){self.save();self.go(Splash(self.cfg.splash));}
            if button("场景预览",561.,583.,263.,69.,false){self.go(Menu);}
            if button("完成",847.,583.,263.,69.,true){self.save();self.settings.sub=0;}
            center("F1   场景预览        F11   全屏        F12   截图",723.,703.,21.,a(WHITE,0.75));
            return;
        }
        if section==7{
            Plate::new(254.,245.,1092.,411.).fill(a(INK,0.96));
            center("隐私说明",800.,327.,40.,WHITE);
            center("本地版本只在此电脑保存玩家资料、设置和成绩。",800.,417.,27.,WHITE);
            center("未连接 TapTap、账号服务或云同步。",800.,472.,24.,WHITE);
            if button("完成",642.,547.,316.,68.,true){self.settings.sub=0;}
            return;
        }
        if section==5{
            draw_rectangle(206.,20.,1188.,860.,a(INK,0.90));
            let rows=wrap(&self.db.licenses,100);
            self.settings.scroll=(self.settings.scroll+step() as f32*104.-drag().y).clamp(0.,(rows.len() as f32*30.-776.).max(0.));
            for (i,line) in rows.iter().enumerate(){
                let y=61.+30.*i as f32-self.settings.scroll;
                if (46.0..856.).contains(&y){fit(line,260.,y,20.,1078.,WHITE);}
            }
            return;
        }
        if section<=2{
            let avatar=section==1;
            let count=if avatar{self.db.avatars.len()}else{self.db.local_song_count()};
            let page_size=if avatar{24}else{12};
            let pages=count.div_ceil(page_size);
            let by=step()+if clicked(978.,785.,96.,83.){1}else if clicked(526.,785.,96.,83.){-1}else{0};
            self.settings.page=(self.settings.page as i32+by).rem_euclid(pages as i32) as usize;
            center(if avatar{"选择头像"}else{"选择背景"},800.,65.,41.,WHITE);
            for i in 0..page_size{
                let id=i+self.settings.page*page_size;
                if id>=count{break;}
                let (name,x,y,w,h,on)=if avatar{
                    (&self.db.avatars[id],260.+(i%6) as f32*184.,129.+(i/6) as f32*160.,144.,144.,id==self.cfg.avatar)
                }else{
                    (&self.db.songs[id].thumb,157.+(i%4) as f32*325.,150.+(i/4)as f32*202.,304.,172.,id==self.cfg.background)
                };
                if on||hover(x,y,w,h){draw_rectangle(x-5.,y-5.,w+10.,h+10.,if on{SUN}else{WHITE});}
                image(name,x,y,w,h,WHITE);
                if clicked(x,y,w,h){
                    if avatar{self.cfg.avatar=id;}else{self.cfg.background=id;}
                    self.settings.sub=0;self.sound("Tap1");return;
                }
            }
            arrow(574.,828.,-1.,WHITE);arrow(1026.,828.,1.,WHITE);
            center(&format!("{}    /    {pages}",self.settings.page+1),800.,828.,28.,WHITE);
            return;
        }
        quad(254.,245.,1092.,411.,110.,a(INK,0.94));
        if section==6{
            center("本地数据",800.,327.,43.,WHITE);
            center(&format!("已游玩  {}  次     /     记录  {}  张谱面",self.cfg.plays,self.cfg.records.len()),800.,417.,29.,WHITE);
            center("进度保存在 save/profile.json，无需登录。",800.,477.,24.,WHITE);
            if button("完成",642.,547.,316.,68.,true){self.settings.sub=0;}
        }else{
            let name=section==3;
            if crate::mobile::available(){
                center(if name{"修改昵称"}else{"个人简介"},800.,317.,42.,WHITE);
                center("请在系统文本框中编辑并确认",800.,443.,29.,a(WHITE,0.85));
                if button("取消",409.,543.,341.,72.,false){
                    crate::mobile::cancel_text_input();
                    self.settings.sub=0;
                }
                return;
            }
            let max=if name{16}else{56};
            let text=&mut self.settings.edit;
            while let Some(c)=get_char_pressed(){
                if !c.is_control()&&text.chars().count()<max {text.push(c);}
            }
            if key(KeyCode::Backspace){text.pop();}
            if key(KeyCode::Delete){text.clear();}
            center(if name{"修改昵称"}else{"个人简介"},800.,317.,42.,WHITE);
            quad(363.,376.,874.,88.,23.,WHITE);
            fit(&format!("{}{}",text,if (get_time()*2.) as u32%2==0{"|"}else{""}),397.,422.,31.,793.,INK);
            right(&format!("{}  /  {max}",text.chars().count()),1201.,493.,21.,WHITE);
            if button("取消",409.,543.,341.,72.,false){self.settings.sub=0;}
            if button("确定",803.,543.,341.,72.,true)||key(KeyCode::Enter){
                if name && !text.trim().is_empty(){self.cfg.name=text.trim().into();}
                else if !name{self.cfg.bio=text.trim().into();}
                self.settings.sub=0;
            }
        }
    }
    pub fn fix(&mut self){
        bg("MainStoryLegacyBlur",0.55);
        quad(242.,73.,1116.,766.,205.,a(INK,0.79));
        title("音频问题疑难解答",399.,166.,48.,838.,WHITE);
        for (i,line) in [
            "如果音乐卡顿、失真或断续，可以尝试增大音频缓冲区。",
            "较小的缓冲区能降低延迟，但部分设备可能无法稳定播放。",
            "请在下方选择能稳定播放测试音频的最小值。",
        ].iter().enumerate(){fit(line,374.-i as f32*14.,268.+56.*i as f32,26.,886.,WHITE);}
        label("DSP Buffer",315.,480.,32.,WHITE);
        right(if self.audio.available(){"音频设备已连接"}else{"静音模式"},1153.,481.,22.,CYAN_LIGHT);
        for (i,n) in [0,128,256,512,1024,2048].into_iter().enumerate(){
            let title=if n==0{"自动".into()}else{n.to_string()};
            if button(&title,297.+i as f32*147.,534.,136.,61.,n==self.cfg.buffer){
                if self.audio.reopen(n){self.cfg.buffer=n;self.settings.test=false;}
                else{self.notice("当前设备不支持此缓冲区大小");}
            }
        }
        if button(if self.settings.test{"停止播放"}else{"播放测试音频"},512.,669.,409.,79.,true){
            self.settings.test=!self.settings.test;
            if self.settings.test{self.audio.bgm("TouchToStart0");}else{self.audio.stop();}
        }
        if back(){self.sound("Tap2");self.settings.test=false;self.go(Settings);}
    }
    pub fn credits(&mut self){
        let t=self.page_time;
        bg("BG",0.51);
        if self.credits_pos<0.{
            icon("Phigros",800.,398.,410.,WHITE);
            center("点击屏幕开始",800.,589.,32.,a(WHITE,0.77+0.23*(t*2.7).sin()));
            if hit(){self.credits_pos=0.;self.audio.bgm("AboutUs1");}
        }else{
            self.credits_pos=(self.credits_pos+get_frame_time()*108.+step()as f32*420.-drag().y).max(0.);
            let mut y=890.-self.credits_pos;
            let credits=&self.db.credits;
            for (i,s) in credits[0].lines().enumerate(){
                if (-40.0..935.).contains(&y){middle(s,800.,y,if i==0{36.}else{24.},1200.,WHITE);}
                y+=36.;
            }
            for group in [1,3]{
                y+=90.;
                let mut end=y;
                for j in 0..2{
                    let mut row=y;
                    for text in credits[group+j].lines(){
                        if (-32.0..932.).contains(&row){fit(text,158.+j as f32*679.,row,19.,596.,WHITE);}
                        row+=28.;
                    }
                    end=end.max(row);
                }
                y=end;
            }
            if y<900.{center("再次感谢所有为 Phigros 提供帮助的个人或团体！",800.,y+126.,34.,WHITE);center("And You.",800.,y+365.,55.,WHITE);}
            if is_mouse_button_down(MouseButton::Left)||is_key_down(KeyCode::Space){self.hold+=get_frame_time();}else{self.hold=0.;}
            label("长按以跳过",47.,53.,20.,a(WHITE,0.73));
            draw_rectangle(46.,78.,121.*self.hold.min(1.),3.,WHITE);
            if y< -507.||self.hold>=1.0{self.go(Settings);}
        }
        if escape(){self.go(Settings);}
    }
}

