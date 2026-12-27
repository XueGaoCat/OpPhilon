use super::*;

fn action(p:Plate,text:&str,enabled:bool,primary:bool)->bool{
    let hover=enabled&&p.hover();
    let (fg,bg)=if primary{(INK,if hover{WHITE}else{CYAN_LIGHT})}
        else{(WHITE,a(WHITE,if hover{0.2}else{0.08}))};
    p.fill(a(bg,if enabled{1.}else{0.35}));
    p.caption(text,22.,a(fg,if enabled{1.}else{0.38}));
    enabled&&p.clicked()
}

fn folder_icon(x:f32,y:f32,c:Color){
    draw_rectangle(x,y-10.,31.,22.,c);
    draw_rectangle(x+1.,y-14.,13.,5.,c);
    draw_line(x,y-5.,x+31.,y-5.,1.5,a(INK,0.54));
}

fn size(bytes:u64)->String{
    let mut number=bytes as f64;
    for unit in ["B","KB","MB","GB","TB"]{
        if number<1024.{
            return if unit=="B"{format!("{bytes} B")}else{format!("{number:.1} {unit}")};
        }
        number/=1024.;
    }
    format!("{number:.1} PB")
}

impl Panel{
    pub(super) fn shortcuts(&mut self,enabled:bool){
        let rail=PANEL.row(155.,588.).col(0.,SIDEBAR);
        rail.fill(a(WHITE,0.046));
        let title=rail.row(164.,48.);
        label(if crate::mobile::available(){"应用文件夹"}else{"常用位置"},title.x+34.,title.cy(),19.,a(WHITE,0.68));
        let places=&self.browser.places.shortcuts;
        let pages=places.len().div_ceil(SHORTCUTS);
        if pages>1{
            let change=title.col(156.,111.);
            if change.hover(){change.fill(a(WHITE,0.11));}
            change.caption(&format!("{} / {}   ›",self.page+1,pages),18.,WHITE);
            if enabled&&change.clicked(){self.page=(self.page+1)%pages;}
        }
        let mut target=None;
        for (i,(title,path)) in places.iter().skip(self.page*SHORTCUTS).take(SHORTCUTS).enumerate(){
            let p=rail.row(220.+66.*i as f32,60.);
            let active=path==&self.browser.dir;
            if active{p.fill(a(CYAN_LIGHT,0.16));p.col(0.,5.).fill(CYAN_LIGHT);}
            else if p.hover(){p.fill(a(WHITE,0.08));}
            let tone=if active{CYAN_LIGHT}else{WHITE};
            folder_icon(p.x+31.,p.cy(),a(tone,0.83));
            fit(title,p.x+80.,p.cy(),22.,p.w-94.,tone);
            if enabled&&p.clicked(){target=Some(path.clone());}
        }
        if let Some(target)=target{self.visit(target);}
        if crate::mobile::available(){
            let line=rail.row(625.,40.);
            label("要从其他位置导入？",line.x+33.,line.cy(),19.,a(WHITE,0.78));
            label("点下方「系统文件」",line.x+24.,line.cy()+32.,19.,CYAN_LIGHT);
        }
    }

    pub(super) fn path_bar(&mut self,enabled:bool){
        let p=LIST.row(166.,58.);
        let parent=self.browser.parent();
        let up=p.col(18.,135.);
        if (action(up,"上一层",enabled&&parent.is_some(),false)||enabled&&key(KeyCode::Backspace))
            &&let Some(dir)=parent{self.visit(dir);}
        let shown=if crate::mobile::available(){
            let tail=self.browser.dir.strip_prefix(&self.browser.places.root).unwrap_or(&self.browser.dir);
            Path::new("OpPhilon").join(tail).display().to_string()
        }else{self.browser.dir.display().to_string()};
        // The end, including the current folder, is the useful part of long paths.
        let width=p.w-314.;
        let display=if text_width(&shown,22.)>width{
            let mut rev=String::new();
            let mut w=0.;
            for ch in shown.chars().rev(){
                w+=text_width(&ch.to_string(),22.);
                if w>width-30.{break;}
                rev.push(ch);
            }
            format!("…{}",rev.chars().rev().collect::<String>())
        }else{shown};
        fit(&display,p.x+177.,p.cy(),22.,width,WHITE);
        if action(p.col(p.w-127.,107.),"刷新",enabled,false)||enabled&&key(KeyCode::F5){
            self.browser.visit(self.browser.dir.clone());self.reset_rows();
        }
    }

    pub(super) fn columns(&mut self,enabled:bool){
        let p=LIST.row(232.,51.);
        p.fill(a(BLACK,0.22));
        let (selected,total)=self.browser.selection_count();
        if self.browser.kind.multiple(){
            let all=selected==total&&total>0;
            let cell=p.col(15.,109.);
            if cell.hover(){cell.fill(a(WHITE,0.08));}
            cell.caption(if all{"取消全选"}else{"全选"},19.,a(CYAN_LIGHT,if total>0{1.}else{0.4}));
            if enabled&&total>0&&(cell.clicked()||ctrl()&&key(KeyCode::A)){self.browser.select_visible(all);}
        }
        for (order,text,offset) in [(Order::Name,"文件名",119.),(Order::Size,"大小",819.)]{
            let cell=p.col(offset,152.);
            let active=order==self.browser.order;
            let tone=if active{WHITE}else{a(WHITE,0.63)};
            if cell.hover(){cell.fill(a(WHITE,0.08));}
            label(text,cell.x+17.,cell.cy(),19.,tone);
            if active{
                let dy=if self.browser.reverse{5.}else{-5.};
                draw_triangle(vec2(cell.x+95.,cell.cy()+dy),vec2(cell.x+88.,cell.cy()-dy),
                    vec2(cell.x+102.,cell.cy()-dy),CYAN_LIGHT);
            }
            if enabled&&cell.clicked(){self.browser.reorder(order,&self.search.text);self.reset_rows();}
        }
        center("类型",p.x+752.,p.cy(),19.,a(WHITE,0.63));
    }

    fn navigate(&mut self,limit:f32){
        let n=self.browser.visible.len();
        if n==0{return;}
        let dt=get_frame_time();
        let scroll=&mut self.scroll;
        if pressed()&&LIST.contains(pointer_start()){scroll.start();}
        if scroll.tracking{
            if down()||drag().y!=0.{scroll.drag(-drag().y,dt,limit);}
            if released()||!down(){scroll.release(limit,0.28,ROW);}
        }
        let wheel=mouse_wheel().1;
        if wheel!=0.{scroll.to((scroll.target()-wheel.signum()*ROW*2.).clamp(0.,limit));}
        let start=(scroll.target()/ROW).round().max(0.) as usize;
        let i=self.cursor.unwrap_or(start).min(n-1);
        let next=if key(KeyCode::Home){Some(0)}
            else if key(KeyCode::End){Some(n-1)}
            else if key(KeyCode::Up){Some(i.saturating_sub(1))}
            else if key(KeyCode::Down){Some((i+usize::from(self.cursor.is_some())).min(n-1))}
            else if key(KeyCode::PageUp){Some(i.saturating_sub(7))}
            else if key(KeyCode::PageDown){Some((i+7).min(n-1))}else{None};
        if let Some(j)=next{
            self.cursor=Some(j);
            let y=j as f32*ROW;
            scroll.to(scroll.target().clamp(y+ROW-LIST.h,y).clamp(0.,limit));
        }
        if key(KeyCode::Space){self.activate(i,false);}
        else if key(KeyCode::Enter)||key(KeyCode::KpEnter){
            if !self.browser.chosen.is_empty(){self.confirm();}
            else{self.activate(i,true);}
        }
    }

    pub(super) fn rows(&mut self,enabled:bool){
        let limit=(self.browser.visible.len() as f32*ROW-LIST.h).max(0.);
        if enabled{self.navigate(limit);}
        self.scroll.tick(get_frame_time());
        let count=self.browser.visible.len();
        let list=&self.browser;
        if count==0{
            let message=if list.busy(){"正在读取文件夹…"}
                else if !list.error.is_empty(){"无法显示文件"}
                else if !self.search.text.is_empty(){"没有匹配的文件或文件夹"}
                else{"这里还没有可导入的文件"};
            center(message,LIST.cx(),LIST.cy()-17.,28.,WHITE);
            let hint=if !list.error.is_empty(){&list.error}
                else if !self.search.text.is_empty(){"换个关键词，或清除搜索"}
                else if crate::mobile::available(){"可从系统文件选择器中导入，或将文件放进上方目录后刷新"}
                else{"试试其他目录，或直接将文件拖到这里"};
            middle(hint,LIST.cx()-12.,LIST.cy()+34.,20.,767.,a(WHITE,0.62));
            return;
        }
        let mut clicked=None;
        let first=(self.scroll.pos/ROW).floor().max(0.) as usize;
        clip_rows(LIST.y,LIST.y+LIST.h,||{
            for i in first..(first+9).min(count){
                let Some(file)=list.at(i)else{continue;};
                let p=LIST.row(LIST.y+ROW*i as f32-self.scroll.pos,ROW-2.);
                let inside=|v:Vec2|LIST.contains(v)&&p.contains(v);
                let selected=list.chosen.contains(&file.path);
                let tone=if selected{CYAN_LIGHT}else{WHITE};
                let alpha=if selected{0.135}else if inside(mouse()){0.10}else if i%2==0{0.045}else{0.018};
                p.fill(a(tone,alpha));
                if self.cursor==Some(i){p.col(0.,4.).fill(CYAN_LIGHT);}
                let (x,y)=(p.x+38.,p.cy());
                if file.folder{
                    folder_icon(x-8.,y,a(SUN,0.94));
                    center("文件夹",p.x+752.,y,18.,a(WHITE,0.62));
                    for dy in [-9.,9.]{draw_line(p.x+910.,y+dy,p.x+920.,y,2.5,WHITE);}
                }else{
                    if selected{
                        draw_rectangle(x-5.,y-13.,26.,26.,CYAN_LIGHT);
                        draw_line(x,y,x+6.,y+6.,3.,INK);
                        draw_line(x+6.,y+6.,x+17.,y-6.,3.,INK);
                    }else{draw_rectangle_lines(x-5.,y-13.,26.,26.,3.,a(WHITE,0.55));}
                    let ext=file.path.extension().unwrap_or_default().to_string_lossy().to_uppercase();
                    middle(&ext,p.x+752.,y,18.,139.,a(tone,0.7));
                    right(&size(file.bytes),p.x+948.,y,19.,a(tone,0.73));
                }
                trimmed(&file.name,p.x+93.,y,24.,566.,tone);
                if enabled&&activated(inside){clicked=Some(i);}
            }
        });
        if limit>0.{
            let bar=LIST.col(LIST.w-8.,5.);
            let height=(LIST.h*LIST.h/(limit+LIST.h)).max(30.);
            bar.fill(a(WHITE,0.08));
            bar.row(LIST.y+(LIST.h-height)*(self.scroll.pos/limit).clamp(0.,1.),height).fill(a(WHITE,0.58));
        }
        if let Some(i)=clicked{self.activate(i,false);}
    }

    pub(super) fn footer(&mut self,enabled:bool){
        let p=PANEL.row(743.,102.);
        p.fill(a(BLACK,0.33));
        let buttons=p.row(762.,64.);
        let count=self.browser.chosen.len();
        if action(buttons.col(24.,233.),"系统文件",enabled,false){self.system();return;}
        let x=p.x+SIDEBAR+28.;
        let status=if !self.browser.error.is_empty(){self.browser.error.clone()}
            else if count==0{format!("共 {} 个文件",self.browser.selection_count().1)}
            else if count==1{self.browser.chosen.first().unwrap().file_name().unwrap_or_default().to_string_lossy().into_owned()}
            else{format!("已选择 {count} 个文件")};
        trimmed(&status,x,p.cy(),21.,416.,if self.browser.error.is_empty(){WHITE}else{SUN});
        if count>0&&action(buttons.col(744.,110.),"清空",enabled,false){self.browser.chosen.clear();}
        if action(buttons.col(873.,153.),"取消",enabled,false){self.result=Some(vec![]);}
        let submit=if count>1{format!("导入  ( {count} )")}else{"导入".into()};
        if action(buttons.col(1038.,215.),&submit,enabled&&count>0,true){self.confirm();}
    }
}
