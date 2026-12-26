//! Saturn OS window, collection reader, illustration browser and replay switch.
use super::*;
use motion::Scroll;

#[derive(Default)]
pub struct Saturn{
    pub folder:Option<usize>,
    selected:Option<usize>,
    list:Scroll,body:Scroll,art:Scroll,
    covers:bool,full:Option<usize>,lines:Vec<String>,
    panels:Option<RenderTarget>,
    pub confirm:bool,
}
const NAMES:[&str;14]=["额外章节","冰封世界","废土之下","幽蓝边界","管道迷宫","霓虹灯牌","方舟蜃景","时钟链接","忘忧宫","弭刻日","盗乐行","无相乡","极星卫","凌日潮汐"];
const IMG:[&str;14]=["Single","Dlyrotz","光","HumaN","MainStory4","MainStory5","MainStory6","MainStory7","SideStory1","SideStory2","SideStory3","SideStory4","SATELLITE","MainStory8_2"];
const PANEL:Color=color_u8!(29,35,37,255);
const BAR:Color=color_u8!(26,51,64,255);
const AZURE:Color=color_u8!(23,108,166,255);
const FAINT:Color=color_u8!(188,194,197,255);
const SUB:[&str;14]=["","第一章","第二章","第三章","第四章","第五章","第六章","第七章","支线章节一","支线章节二","支线章节三","支线章节四","外传章节","第八章"];

impl Saturn{
    pub fn show_covers(&mut self){*self=Self{covers:true,..Default::default()};}
}
pub fn wrap(text:&str,cols:usize)->Vec<String>{
    let mut rows=vec![];
    for line in text.lines(){
        let mut row=String::new();let mut width=0;
        for ch in line.chars(){
            let span=if ch.is_ascii(){1}else{2};
            if width+span>cols {
                rows.push(std::mem::take(&mut row));width=0;
            }
            row.push(ch);width+=span;
        }
        rows.push(row);
    }
    rows
}
fn picture(db:&Data,id:usize)->&str{
    if matches!(id,1..=3|12){db.songs[db.find(IMG[id])].thumb.as_str()}else{IMG[id]}
}
fn desktop(){
    clear_background(BLACK);
    let b=bounds();
    let cols=((b.w-47.)/102.).ceil().max(1.) as usize+1;
    let rows=((b.h-66.)/98.).ceil().max(1.) as usize+1;
    for i in 0..cols{for j in 0..rows{
        let x=b.x+47.+i as f32*102.;let y=b.y+66.+j as f32*98.;
        for (r,alpha) in [(12.,0.013),(8.,0.015),(5.,0.02)]{
            draw_circle(x,y,r,a(WHITE,alpha));
        }
    }}
}
fn caption(name:&str,x:f32,y:f32,w:f32){
    draw_rectangle(x,y,w,29.,AZURE);
    draw_triangle(vec2(x+w,y),vec2(x+w+12.,y+14.5),vec2(x+w,y+29.),AZURE);
    fit(name,x+10.,y+15.,20.,w-12.,WHITE);
}
fn window(name:&str,enabled:bool)->bool{
    desktop();
    gradient(213.,47.,1175.,802.,0.,PANEL,color_u8!(19,19,19,255));
    draw_rectangle(204.,47.,1194.,26.,BAR);
    caption(name,204.,46.,123.);
    let hot=enabled&&hover(1344.,42.,58.,39.);
    draw_rectangle(1346.,46.,52.,27.,if hot{MAROON}else{color_u8!(100,65,57,255)});
    center("×",1372.,60.,20.,a(WHITE,0.68));
    enabled&&(clicked(1344.,42.,58.,39.)||escape())
}
fn tile(db:&Data,id:usize,x:f32,y:f32,read:usize,total:usize,hot:bool){
    let w=238.;let h=123.;
    let pic=if id==14{"IllustrationsCover"}else{picture(db,id)};
    image(pic,x,y,w,h,WHITE);
    gradient(x,y+20.,w,h-20.,0.,a(BLACK,0.),a(BLACK,0.63));
    if id==14{right("曲绘",x+w-12.,y+80.,23.,WHITE);}
    else{
        right(SUB[id],x+w-12.,y+59.,14.,WHITE);
        right(NAMES[id],x+w-12.,y+80.,23.,WHITE);
    }
    let ratio=if total>0{(read as f32/total as f32).min(1.)}else{0.};
    draw_rectangle(x,y+100.,w,5.,a(WHITE,0.22));
    draw_rectangle(x,y+100.,w*ratio,5.,WHITE);
    draw_rectangle(x,y+105.,w,18.,a(BLACK,0.53));
    let progress=if total==0{"未收录剧情".to_owned()}else if id==14{format!("已查看 {read} / {total}")}else{format!("完成度 {:.0}%",ratio*100.)};
    right(&progress,x+w-6.,y+114.,12.,WHITE);
    if hot{draw_rectangle_lines(x,y,w,h,3.,WHITE);}
}
fn read_key(file:&data::FileEntry)->String{format!("{}-{}",file.id,file.part)}
fn pan(scroll:&mut Scroll,enabled:bool,limit:f32,amount:f32){
    let dt=get_frame_time().min(0.08);
    if enabled&&pressed(){scroll.start();}
    if scroll.tracking{
        if drag().y!=0.||down(){scroll.drag(-drag().y,dt,limit);}
        if released()||!down(){scroll.release(limit,0.30,0.);}
    }
    if enabled && !scroll.tracking {
        let wheel=step();
        if wheel!=0{scroll.to((scroll.target()+wheel as f32*amount).clamp(0.,limit));}
        if key(KeyCode::Home){scroll.to(0.);}
        if key(KeyCode::End){scroll.to(limit);}
    }
    scroll.tick(dt);
}
impl App{
    pub fn saturn_boot(&mut self){
        let t=self.page_time;
        desktop();
        icon("SaturnOSLaunchCenter",800.,441.,484.,WHITE);
        let d=724.-340.*ease(t*2.);
        for k in [-1.,1.]{
            let tex=texture("SaturnOSLaunchSide");
            draw_texture_ex(&tex,800.+k*d-107.,274.,WHITE,DrawTextureParams{dest_size:Some(vec2(214.,324.)),flip_x:k>0.,..Default::default()});
        }
        center("Powered by PhigrOS",800.,811.,23.,WHITE);
        draw_rectangle(583.,742.,434.,12.,a(WHITE,0.18));
        draw_rectangle(583.,742.,434.*(t/1.7).clamp(0.,1.),12.,WHITE);
        if escape(){self.go(Chapters);}else if t>1.90||hit(){self.go(Saturn);}
    }
    pub fn saturn_screen(&mut self){
        if let Some(i)=self.saturn.full {self.view_art(i);return;}
        if self.saturn.covers {self.art_grid();return;}
        if let Some(folder)=self.saturn.folder{self.file_list(folder);return;}
        let active=!self.saturn.confirm;
        if window("//COLLECTION",active){self.load_page(Chapters);return;}
        for (x,w,text,tw) in [(247.,493.,"MAIN_STORY",120.),(809.,238.,"SIDE_STORY",122.),(1115.,239.,"MISC.",64.)]{
            draw_rectangle(x,114.,tw,32.,a(WHITE,0.63));
            fit(text,x+9.,130.,19.,tw-15.,BAR);
            draw_line(x,146.,x+w,146.,1.,a(WHITE,0.6));
        }
        let mut totals=[0;14];let mut read=[0;14];
        for f in &self.db.files{
            totals[f.folder]+=1;
            if self.cfg.read_files.contains(&read_key(f)){read[f.folder]+=1;}
        }
        for id in 0..=14 {
            let (x,y)=match id{
                0=>(1115.,161.),
                1..=7=>(247.+((id-1)%2) as f32*255.,161.+((id-1)/2) as f32*140.),
                8..=11=>(809.,161.+(id-8) as f32*140.),
                12=>(1115.,301.),13=>(502.,581.),_=>(1115.,441.),
            };
            let (seen,all)=if id==14{(self.cfg.viewed_art.len(),self.db.chapters[0].members.len())}else{(read[id],totals[id])};
            tile(&self.db,id,x,y,seen,all,active&&hover(x,y,238.,123.));
            if active&&clicked(x,y,238.,123.){
                if id==14{self.saturn.show_covers();}
                else if all==0{self.notice("本次范围未收录第八、九章剧情。");return;}
                else{self.saturn=Saturn{folder:Some(id),..Default::default()};}
                self.sound("收集品打开");return;
            }
        }
        let replay=self.rehearsal.is_some();
        image(if replay{"ReplayOn"}else{"ReplayOff"},1115.,626.,238.,80.,WHITE);
        right(if replay{"ON"}else{"OFF"},1343.,644.,15.,FAINT);
        right("重演",1343.,685.,23.,WHITE);
        draw_line(248.,718.,1349.,718.,1.8,WHITE);
        label("收集品总完成度",250.,740.,17.,WHITE);
        let ratio=read.iter().sum::<usize>() as f32/self.db.files.len().max(1) as f32;
        draw_rectangle(247.,758.,1100.,63.,color_u8!(16,30,44,255));
        draw_rectangle(247.,758.,1100.*ratio,63.,AZURE);
        for n in 0..((1100.*ratio-62.).max(0.)/9.) as usize{
            let x=247.+n as f32*9.;draw_line(x,821.,x+62.,758.,2.,a(BLACK,0.21));
        }
        draw_rectangle(246.+1100.*ratio,758.,3.,63.,WHITE);
        right(&format!("{:.0}",ratio*100.),1280.,778.,86.,WHITE);
        right("%",1342.,786.,56.,WHITE);
        if active&&clicked(1115.,626.,238.,80.){self.saturn.confirm=true;self.sound("Message");}
        if self.saturn.confirm{self.confirm_replay();}
    }
    pub fn toggle_replay(&mut self){
        if let Some(profile)=self.rehearsal.take(){
            self.cfg=profile;
            self.lib=Library::new(&self.db,&self.cfg);
            self.rks=self.cfg.rks(&self.db.songs);
            self.notice("重演已关闭，本地记录已恢复");
        }else{
            self.save();
            self.rehearsal=Some(self.cfg.clone());
            self.notice("重演已开启，可在选曲页进入对应事件");
        }
    }
    fn confirm_replay(&mut self){
        full_rect(a(BLACK,0.57));
        gradient(256.,199.,1090.,530.,0.,color_u8!(10,34,49,251),color_u8!(17,39,55,248));
        for x in (260..1340).step_by(72){
            for y in (200..672).step_by(82){
                draw_line(x as f32,y as f32,x as f32,(y+82) as f32,1.,a(WHITE,0.11));
            }
        }
        draw_rectangle_lines(256.,199.,1090.,530.,3.,a(WHITE,0.9));
        draw_poly(800.,199.,4,34.,0.,BLACK);
        draw_poly_lines(800.,199.,4,25.,0.,3.,WHITE);
        center("i",800.,199.,25.,WHITE);
        let on=self.rehearsal.is_some();
        center("开启“重演”后，可以在选曲页重新体验部分异常场景。",800.,317.,27.,WHITE);
        center("关闭“重演”或退出游戏后，将丢弃重演期间的修改。",800.,358.,26.,WHITE);
        center(if on{"要关闭“重演”吗？"}else{"要开启“重演”吗？"},800.,440.,27.,WHITE);
        let cancel=Plate::new(551.,551.,230.,53.);
        let yes=Plate::new(798.,551.,230.,53.);
        for (p,text) in [(cancel,"否"),(yes,"是")]{
            p.fill(if p.hover(){CYAN_LIGHT}else{WHITE});p.caption(text,24.,INK);
        }
        if cancel.clicked()||escape(){self.saturn.confirm=false;}
        else if yes.clicked()||key(KeyCode::Enter){self.toggle_replay();self.saturn.confirm=false;}
    }


    fn file_list(&mut self,id:usize){
        if escape()||activated(|p|Rect::new(43.,762.,325.,124.).contains(LEFT.inverse(p))){
            self.saturn=Default::default();self.sound("收集品关闭");return;
        }
        let files:Vec<_>=self.db.files.iter().filter(|f|f.folder==id).collect();
        if files.is_empty(){self.saturn=Default::default();return;}
        let idx=self.saturn.selected.unwrap_or(0).min(files.len()-1);
        let mut which=idx;
        let limit=(files.len() as f32*60.-480.).max(0.);
        pan(&mut self.saturn.list,mouse().x<391.,limit,135.);
        if key(KeyCode::PageDown){which=(idx+1).min(files.len()-1);}
        if key(KeyCode::PageUp){which=idx.saturating_sub(1);}
        if which!=idx{
            let dy=which as f32*60.;
            self.saturn.list.to(self.saturn.list.pos.clamp(dy-420.,dy).clamp(0.,limit));
        }
        if activated(|p|Rect::new(49.,275.,322.,480.).contains(LEFT.inverse(p))){
            let y=LEFT.inverse(mouse()).y-275.+self.saturn.list.pos;
            if y>=0.&&y<files.len() as f32*60.{which=(y/60.) as usize;}
        }
        let file=files[which];
        if self.saturn.selected!=Some(which) {
            self.saturn.selected=Some(which);
            self.saturn.body=Scroll::default();
            self.saturn.lines=wrap(&file.body,66);
            self.cfg.read_files.insert(read_key(file));
            if which!=idx{self.sound("Tap5");}
        }
        let text_len=self.saturn.lines.len() as f32*43.;
        pan(&mut self.saturn.body,mouse().x>=391.,(text_len-544.).max(0.),138.);
        let rt=self.saturn.panels.get_or_insert_with(||render_target(1600,900));
        rt.texture.set_filter(FilterMode::Linear);
        set_camera(&Camera2D{render_target:Some(rt.clone()),viewport:None,..camera()});
        clear_background(BLACK);
        gradient(40.,0.,335.,900.,0.,color_u8!(17,43,54,255),color_u8!(7,13,16,255));
        draw_rectangle(40.,0.,335.,29.,AZURE);
        fit("FOLDER_INFORMATION",53.,15.,20.,306.,WHITE);
        image(picture(&self.db,id),43.,29.,332.,178.,WHITE);
        gradient(43.,89.,332.,119.,0.,a(BLACK,0.),a(BLACK,0.74));
        right(SUB[id],363.,142.,15.,WHITE);
        right(NAMES[id],363.,167.,24.,WHITE);
        let read=files.iter().filter(|f|self.cfg.read_files.contains(&read_key(f))).count();
        draw_rectangle(45.,181.,330.,4.,a(WHITE,0.31));
        draw_rectangle(45.,181.,330.*read as f32/files.len() as f32,4.,WHITE);
        right(&format!("完成度 {:.0}%",100.*read as f32/files.len() as f32),361.,197.,14.,WHITE);
        draw_rectangle(54.,224.,117.,25.,a(WHITE,0.62));
        label("CONTENT",74.,237.,18.,BAR);
        draw_line(53.,249.,371.,249.,1.,FAINT);
        rt_clip(275,480);
        for (j,f) in files.iter().enumerate(){
            let y=275.+j as f32*60.-self.saturn.list.pos;
            if !(215.0..755.0).contains(&y){continue;}
            let active=which==j;
            let hover=Rect::new(51.,y,319.,56.).contains(LEFT.inverse(mouse()));
            draw_rectangle(51.,y,319.,56.,if active{WHITE}else{a(WHITE,if hover{0.23}else{0.10})});
            fit(&f.title,76.,y+28.,25.,287.,if active{BAR}else{a(WHITE,0.65)});
        }
        rt_unclip();
        draw_line(54.,766.,368.,766.,1.,a(WHITE,0.54));
        right(&format!("{}/{}",which+1,files.len()),360.,789.,18.,FAINT);
        label("< BACK",77.,853.,34.,color_u8!(96,193,255,255));
        gradient(408.,0.,1165.,900.,0.,PANEL,color_u8!(19,19,19,255));
        draw_rectangle(408.,0.,1165.,29.,BAR);
        caption("FILE_CONTENT",408.,0.,118.);
        label("ANALYSIS COMPLETED.",544.,14.,13.,a(WHITE,0.55));
        fit(&file.title,440.,98.,64.,1087.,WHITE);
        for (x,w,title,value,max) in [(441.,109.,"收集时间",&file.date,162.),(703.,109.,"保管单位",&file.author,163.),(985.,80.,"等级",&file.category,340.)]{
            draw_rectangle(x,161.,w,34.,WHITE);
            middle(title,x+w/2.,178.,22.,w-9.,BAR);fit(value,x+w+10.,178.,21.,max-28.,WHITE);
        }
        draw_line(441.,195.,1538.,195.,1.8,WHITE);
        rt_clip(221,576);
        for (i,line) in self.saturn.lines.iter().enumerate(){
            let y=251.+i as f32*43.-self.saturn.body.pos;
            if (197.0..817.).contains(&y){fit(line,445.,y,29.,1075.,WHITE);}
        }
        rt_unclip();
        fit(&file.extra,446.,846.,20.,1044.,a(WHITE,0.73));
        set_camera(&camera());desktop();
        LEFT.paint(&rt.texture);RIGHT_PANEL.paint(&rt.texture);
    }
    fn art_grid(&mut self){
        if window("//ILLUSTRATION",true){self.saturn=Default::default();return;}
        let ids=gallery_ids(&self.db);
        let limit=(ids.len().div_ceil(5) as f32*123.-689.).max(0.);
        pan(&mut self.saturn.art,true,limit,180.);
        let y0=119.-self.saturn.art.pos;
        let mut selected=None;
        clip_rows(119.,806.,||{
            for (j,&id) in ids.iter().enumerate(){
                let x=256.+(j%5) as f32*225.;
                let y=y0+(j/5) as f32*123.;
                if y+109.<119.||y>806.{continue;}
                let s=&self.db.songs[id];
                let hot=hover(x,y,192.,105.);
                draw_rectangle(x,y,192.,105.,a(WHITE,if hot{0.88}else{0.23}));
                image(&s.thumb,x+3.,y+3.,186.,99.,WHITE);
                if hot&&(119.0..806.).contains(&mouse().y)&&clicked(x,y,192.,105.){selected=Some(id);}
            }
        });
        if let Some(id)=selected{self.saturn.full=Some(id);self.sound("Tap1");}
    }
    fn view_art(&mut self,id:usize){
        let s=&self.db.songs[id];
        self.cfg.viewed_art.insert(s.id.clone());
        bg(&s.blur,0.27);
        let tex=texture(&s.cover);
        let b=bounds();
        let size=tex.size()*((b.w/tex.width()).min(b.h/tex.height()));
        draw_texture_ex(&tex,b.center().x-size.x*0.5,b.center().y-size.y*0.5,WHITE,DrawTextureParams{dest_size:Some(size),..Default::default()});
        bottom_gradient(160.,a(BLACK,0.),a(BLACK,0.3));
        icon("Phigros",b.x+90.,b.bottom()-59.,150.,WHITE);
        draw_line(b.x+165.,b.bottom()-71.,b.x+165.,b.bottom()-44.,1.,WHITE);
        label("Illustration",b.x+179.,b.bottom()-66.,11.,WHITE);
        fit(&s.illustrator,b.x+179.,b.bottom()-50.,15.,590.,WHITE);
        if escape()||hit(){self.saturn.full=None;self.sound("Tap2");return;}
        if key(KeyCode::P){self.select_song(id);return;}
        let by=step();
        if by!=0 {
            let ids=gallery_ids(&self.db);
            let current=ids.iter().position(|&i|i==id).unwrap_or(0);
            let next=(current as i32+by).rem_euclid(ids.len() as i32) as usize;
            self.saturn.full=Some(ids[next]);self.saturn.art.teleport((next/5) as f32*123.);
        }
    }
}
fn gallery_ids(db:&Data)->&[usize]{&db.chapters[0].members}

// These clipping coordinates belong to the reader texture, not the outer
// letterboxed viewport. They are restored before the two panels are projected.
fn rt_clip(y:i32,h:i32){unsafe{get_internal_gl().quad_gl.scissor(Some((0,900-y-h,1600,h)));}}
fn rt_unclip(){unsafe{get_internal_gl().quad_gl.scissor(None);}}

#[derive(Clone,Copy)]
struct Panel { x:f32,width:f32,near:f32,far:f32 }
const LEFT:Panel=Panel{x:40.,width:335.,near:24.,far:68.};
const RIGHT_PANEL:Panel=Panel{x:408.,width:1165.,near:68.,far:43.};
impl Panel {
    fn top(self,x:f32)->f32{self.near+(self.far-self.near)*(x-self.x)/self.width}
    fn inverse(self,p:Vec2)->Vec2{
        let top=self.top(p.x);
        vec2(p.x,(p.y-top)*H/(H-2.*top))
    }
    fn paint(self,t:&Texture2D){
        let mut vertices=Vec::with_capacity(50);
        let mut indices=Vec::with_capacity(144);
        for i in 0..=24u16{
            let x=self.x+self.width*(i as f32/24.);
            let y=self.top(x);
            for (yy,v) in [(y,0.),(H-y,1.)]{
                vertices.push(Vertex::new(x,yy,0.,x/W,v,WHITE));
            }
            if i>0{
                let j=i*2;
                indices.extend_from_slice(&[j-2,j,j-1,j-1,j,j+1]);
            }
        }
        draw_mesh(&Mesh{vertices,indices,texture:Some(t.clone())});
    }
}
