//! The normal shuffle button moves the selector through a short, eased
//! sequence. On Random, holding it draws a branch of the current difficulty.
use super::*;

const HOLD:f32=0.62;
const NEIGHBORS:usize=10;

pub(super) struct Travel {
    rows:Vec<usize>,
    from:f32,
    to:f32,
    position:f32,
    elapsed:f32,
    duration:f32,
    difficulty:String,
}

impl Travel{
    fn new(list:&[usize],start:usize,end:usize,difficulty:&str)->Self{
        let (lo,hi)=(start.min(end),start.max(end));
        let first=lo.saturating_sub(NEIGHBORS);
        let last=(hi+NEIGHBORS+1).min(list.len());
        // Use real neighbours at both ends so entering and leaving this
        // temporary view does not change visible rows. Bound texture loads
        // and angular speed on long jumps across the entire catalogue.
        let rows=if hi-lo<=2*NEIGHBORS+4{list[first..last].to_vec()}else{
            let a=lo+NEIGHBORS;
            let b=hi-NEIGHBORS;
            let mut route=list[first..=a].to_vec();
            for i in 1..4{route.push(list[a+(b-a)*i/4]);}
            route.extend_from_slice(&list[b..last]);
            route
        };
        let left=(lo-first) as f32;
        let right=(rows.len()-(last-hi)) as f32;
        let (from,to)=if start<=end{(left,right)}else{(right,left)};
        // Random-button travel animation runs at 2x its original speed.
        let duration=(0.32+0.163*(to-from).abs().sqrt())*0.5;
        Self{rows,from,to,position:from,elapsed:0.,duration,difficulty:difficulty.into()}
    }

    fn step(&mut self,dt:f32)->usize{
        self.elapsed=(self.elapsed+dt.clamp(0.,0.08)).min(self.duration);
        let t=self.elapsed/self.duration;
        // Quintic smoothstep: zero speed and zero acceleration at both ends.
        let progress=t*t*t*(t*(6.*t-15.)+10.);
        self.position=if t>=1.{self.to}else{self.from+(self.to-self.from)*progress.clamp(0.,1.)};
        self.rows[self.position.round() as usize]
    }
}

impl Library{
    pub(super) fn displayed(&self)->(&[usize],f32){
        if let Some(shuffle)=&self.shuffle{(&shuffle.rows,shuffle.position)}
        else{(&self.list,self.scroll.pos/LIST_STEP)}
    }
    fn shuffle_to(&mut self,db:&Data,next:usize){
        let current=self.cursor();
        self.settle(db);
        self.detail=false;
        let difficulty=db.songs[self.song].charts[self.diff].key_name();
        self.shuffle=Some(Travel::new(&self.list,current,next,difficulty));
    }
    pub(in crate::app) fn tick_shuffle(&mut self,db:&Data,dt:f32){
        let Some(tween)=&mut self.shuffle else{return;};
        let id=tween.step(dt);
        let done=tween.elapsed>=tween.duration;
        let diff=db.songs[id].diff(&tween.difficulty);
        if self.song!=id{
            self.change(db,id);
            // A passing song may lack the requested difficulty. Do not carry
            // its fallback to later songs or to the final selection.
            self.diff=diff;
            self.badge.teleport(diff as f32);
        }
        if done{self.settle(db);}
    }
    pub(in crate::app) fn shuffling(&self)->bool{self.shuffle.is_some()}
}

impl App{
    fn random(&mut self){
        let n=self.lib.list.len();
        if n<2{return;}
        let next=(self.lib.cursor()+rand::gen_range(1,n))%n;
        self.lib.shuffle_to(&self.db,next);
        self.sound("Tap5");
    }
    fn has_branches(&self)->bool{
        !self.lib.challenge&&!self.lib.list.is_empty()&&self.lib.shuffle.is_none()
            &&self.db.songs[self.lib.song].id==data::RANDOM_ID
    }
    pub(super) fn random_control(&mut self,button:Plate)->bool{
        let special=self.has_branches();
        let keyboard=key(KeyCode::R);
        if !special{
            self.lib.random_hold=None;
            if button.clicked()||keyboard{self.random();}
            return false;
        }
        if keyboard||pressed()&&button.contains(pointer_start()){
            self.lib.settle(&self.db);
            self.lib.random_hold=Some((self.page_time,keyboard));
        }
        let Some((start,from_key))=self.lib.random_hold else{return false;};
        let held=if from_key{is_key_down(KeyCode::R)}
            else{down()&&button.contains(mouse())&&(mouse()-pointer_start()).length()<25.};
        let clicked=if from_key{is_key_released(KeyCode::R)}else{button.clicked()};
        if !held&&!clicked{self.lib.random_hold=None;return false;}
        let elapsed=(self.page_time-start).max(0.);
        if elapsed>=HOLD{
            self.lib.random_hold=None;
            let song=&self.db.songs[self.lib.song];
            let branches=(0..data::RANDOM_LETTERS.len())
                .filter(|&i|song.branch(self.lib.diff,i).is_some()).collect::<Vec<_>>();
            if branches.is_empty(){self.notice("当前难度没有分支谱面");return true;}
            let index=branches[rand::gen_range(0,branches.len())];
            self.begin_branch(Some(index));
            return true;
        }
        if clicked{self.lib.random_hold=None;self.random();}
        else if elapsed>0.1{
            let p=button.row(button.y+button.h-4.,4.);
            p.col(0.,p.w*elapsed/HOLD).fill(CYAN_LIGHT);
        }
        false
    }

    pub(super) fn art_branch(&mut self,panel:Plate)->bool{
        if !self.has_branches()||self.lib.detail||!self.lib.centered(){return false;}
        let song=&self.db.songs[self.lib.song];
        let image=texture(song.art(self.lib.diff));
        for index in 0..data::RANDOM_LETTERS.len(){
            if song.branch(self.lib.diff,index).is_none(){continue;}
            if activated(|p|letter_at(panel,image.size(),p)==Some(index)){
                self.begin_branch(Some(index));
                return true;
            }
        }
        false
    }
}

// Card outlines measured in normalized cover coordinates, projected with
// the very same centre crop as ui::cover_texture (including the slanted ends).
pub(in crate::app) fn letter_at(panel:Plate,size:Vec2,point:Vec2)->Option<usize>{
    if !panel.contains(point){return None;}
    let scale=((panel.w+slant(panel.h))/size.x).max(panel.h/size.y);
    let uv=(point-vec2(panel.cx(),panel.cy()))/(size*scale)+Vec2::splat(0.5);
    let v=uv*vec2(690.,364.);
    // The paper shapes overlap. Shared edges follow the frontmost letter.
    let cards=[
        [(92.,142.), (164.,134.), (181.,233.), (103.,238.)],
        [(173.,155.),(244.,127.), (251.,214.), (180.,242.)],
        [(255.,144.),(328.,138.), (321.,228.), (238.,234.)],
        [(328.,129.),(412.,142.), (401.,238.), (321.,228.)],
        [(412.,146.),(492.,150.), (496.,249.), (415.,246.)],
        [(502.,140.),(604.,149.), (587.,249.), (489.,238.)],
    ];
    cards.iter().position(|corners|{
        let vertices=corners.map(|(x,y)|vec2(x,y));
        (0..4).all(|i|{
            let a=vertices[i];
            let b=vertices[(i+1)%4];
            (b-a).perp_dot(v-a)>=0.
        })
    })
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn shuffle_is_smooth_bounded_and_preserves_endpoint_rows(){
        let list=(300..700).collect::<Vec<_>>();
        for (from,to) in [(0,1),(350,349),(360,4),(4,396),(25,0),(100,126),(399,0)]{
            let mut t=Travel::new(&list,from,to,"HD");
            assert!(t.rows.len()<=45);
            assert_eq!(t.step(0.),list[from]);
            for (i,pos) in [(from,t.from),(to,t.to)]{
                for offset in -9..=9{
                    let real=i as i32+offset;
                    if (0..list.len() as i32).contains(&real){
                        assert_eq!(t.rows[(pos as i32+offset) as usize],list[real as usize]);
                    }
                }
            }
            let mut prev=t.position;
            for _ in 0..100{
                t.step(1./60.);
                // The random button now runs this travel at 2x speed.
                assert!((t.position-prev)*(t.to-t.from)>=-0.001);
                assert!((t.position-prev).abs()<2.5);
                prev=t.position;
            }
            assert_eq!(t.position,t.to);
            assert_eq!(t.step(0.),list[to]);
        }
    }
    #[test]
    fn six_letters_follow_cover_crop_and_slide(){
        for slide in [0.,94.]{
            let panel=cover_panel().offset(slide,0.);
            for (i,x) in [136.,210.,285.,365.,455.,545.].iter().enumerate(){
                let pos=vec2(panel.cx()+(*x/690.-0.5)*813.,panel.cy()+4.);
                assert_eq!(letter_at(panel,vec2(2048.,1080.),pos),Some(i));
            }
            assert_eq!(letter_at(panel,vec2(2048.,1080.),vec2(panel.cx(),210.)),None);
        }
    }
}
