//! Inline desktop search, with the same results fed by a system keyboard on mobile.
use super::*;

pub(super) fn ctrl()->bool{
    is_key_down(KeyCode::LeftControl)||is_key_down(KeyCode::RightControl)
        ||is_key_down(KeyCode::LeftSuper)||is_key_down(KeyCode::RightSuper)
}

#[derive(Default)]
pub(super) struct Search {
    pub text:String,
    before:Option<String>,
    select_all:bool,
    failed:bool,
}

impl Search {
    pub fn editing(&self)->bool{self.before.is_some()}
    pub(super) fn finish_editing(&mut self){
        if self.before.take().is_some(){crate::mobile::cancel_text_input();}
        self.select_all=false;
    }
    pub fn clear(&mut self){*self=Self::default();}

    /// Returns whether this frame's input belongs to the field. In particular,
    /// Enter confirms text without also opening a song or importing a file.
    pub fn show(&mut self,p:Plate,hint:&str,prompt:&str)->bool{
        self.field(p,hint,prompt,true)
    }
    pub(super) fn field(&mut self,p:Plate,hint:&str,prompt:&str,search:bool)->bool{
        let erase=p.col(p.w-56.,56.);
        let active=self.editing();
        let mobile=crate::mobile::available();
        let clearable=!self.text.is_empty()||self.failed;
        let mut handled=active;
        if active&&mobile{
            if let Some(result)=crate::mobile::poll_text_input(){
                if let crate::mobile::TextResult::Text(s)=result{self.text=s.trim().to_string();}
                self.before=None;
                cancel_pointer();
            }
        }else if clearable&&erase.clicked(){
            self.clear();handled=true;
        }else if p.clicked()||search&&(ctrl()&&key(KeyCode::F)||!active&&key(KeyCode::Slash)){
            self.before.get_or_insert_with(||self.text.clone());
            self.select_all=true;
            clear_input_queue();
            self.failed=mobile&&!crate::mobile::begin_text_input(prompt,&self.text,128,false);
            if self.failed{self.before=None;}
            handled=true;
        }else if active{
            if escape(){
                self.text=self.before.take().unwrap_or_default();
            }else if key(KeyCode::Enter)||key(KeyCode::KpEnter)||pressed()&&!p.contains(pointer_start()){
                self.before=None;
                self.text=self.text.trim().to_owned();
                if pressed(){handled=false;}
            }else{
                if ctrl()&&key(KeyCode::A){self.select_all=true;}
                if key(KeyCode::Backspace)||key(KeyCode::Delete){
                    if self.select_all{self.text.clear();}else{self.text.pop();}
                    self.select_all=false;
                }
                let chars=if ctrl()&&key(KeyCode::V){
                    miniquad::window::clipboard_get().unwrap_or_default()
                }else if ctrl(){String::new()}else{std::iter::from_fn(get_char_pressed).collect()};
                for ch in chars.chars().filter(|c|!c.is_control()).take(128){
                    if self.select_all{self.text.clear();self.select_all=false;}
                    if self.text.chars().count()>=128{break;}
                    self.text.push(ch);
                }
            }
        }

        let edit=self.editing();
        let c=if edit{INK}else{WHITE};
        p.fill(if edit{WHITE}else if p.hover(){a(WHITE,0.2)}else{a(WHITE,0.11)});
        let (x,y)=(p.x+31.,p.cy()-2.);
        let pad=if search{
            draw_circle_lines(x,y,9.,2.6,c);
            draw_line(x+6.,y+6.,x+15.,y+15.,3.,c);
            59.
        }else{22.};
        let width=p.w-pad-if clearable{54.}else{17.};
        let ink=if edit&&self.select_all{color_u8!(14,112,157,255)}else{c};
        if self.failed||self.text.is_empty(){
            trimmed(if self.failed{"无法打开键盘"}else{hint},p.x+pad,p.cy(),21.,width,a(c,0.68));
        }else{
            trimmed(&self.text,p.x+pad,p.cy(),23.,width,ink);
        }
        if edit{
            p.row(p.y+p.h-3.,3.).fill(CYAN_LIGHT);
            if !self.select_all&&get_time()%1.0<0.58{
                let cursor=p.x+pad+text_width(&self.text,23.).min(width)+2.;
                draw_line(cursor,p.cy()-12.,cursor,p.cy()+12.,2.,INK);
            }
        }
        if clearable{
            if erase.hover(){erase.fill(a(c,0.09));}
            for u in [-1.,1.]{draw_line(erase.cx()-8.,p.cy()-u*8.,erase.cx()+8.,p.cy()+u*8.,2.5,fade(c));}
        }
        handled
    }
}
