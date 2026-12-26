//! Public Phira catalog and user-initiated chart installs.
//! No account, login, audio preview requests or score uploads.
mod http;
mod package;
pub use http::{Client, Progress};
pub use package::Depot;
use serde::{Deserialize,Serialize};

pub const CHAPTER:&str="Phira";
pub const PAGE_SIZE:usize=6;
pub const FILTERS:[&str;4]=["全部","上架","特殊","社区"];

#[derive(Debug,Clone,Default,Serialize,Deserialize)]
#[serde(default,rename_all="camelCase")]
pub struct Entry{
    pub id:u32,
    pub name:String,
    pub level:String,
    pub difficulty:f32,
    pub charter:String,
    pub composer:String,
    pub illustrator:String,
    pub illustration:String,
    pub file:String,
    pub rating:Option<f32>,
    pub chart_updated:Option<String>,
}
impl Entry {
    pub fn song_id(&self)->String{format!("Phira.{}",self.id)}
    pub fn difficulty_label(&self)->String{
        let s=self.level.split_whitespace().next().unwrap_or("");
        let label=s.split(['.','-','_']).next().unwrap_or("");
        let label=label.split("Lv").next().unwrap_or("").trim();
        if label.is_empty()||label.chars().count()>5||label.chars().all(|c|c.is_ascii_digit()) {
            "PH".into()
        }else{label.to_uppercase()}
    }
    fn clean(&mut self){
        for value in [&mut self.name,&mut self.level,&mut self.charter,&mut self.composer,&mut self.illustrator]{
            *value=value.trim().chars().filter(|c|!c.is_control()).take(128).collect();
        }
        self.difficulty=if self.difficulty.is_finite(){self.difficulty.clamp(0.,99.9)}else{0.};
        if self.name.is_empty(){self.name=format!("Phira #{}",self.id);}
    }
}

#[derive(Debug,Clone,PartialEq,Eq,Default)]
pub struct Query{
    pub text:String,
    pub filter:usize,
    /// One-based, as in the public API.
    pub page:usize,
}
impl Query{
    /// A pasted URL is parsed for an ID only. It is never requested verbatim.
    pub fn id(&self)->Result<Option<u32>,String>{
        let text=self.text.trim();
        if text.is_empty(){return Ok(None);}
        let id=if let Some(s)=text.strip_prefix('#'){
            s.trim()
        }else if text.chars().all(|c|c.is_ascii_digit()){
            text
        }else if text.contains("://") || text.contains("/chart/"){
            // Paste parsing uses the desktop URL type. Mobile only accepts a
            // numeric ID (or `#id`) until the online catalog is wired up.
            #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
            {
                let link=if text.contains("://"){text.to_owned()}else{format!("https://{text}")};
                let url=reqwest::Url::parse(&link).map_err(|_|"谱面链接格式有误")?;
                if !matches!(url.host_str(),Some("phira.moe"|"www.phira.moe"|"phira.5wyxi.com"|"api.phira.cn")){
                    return Err("请粘贴 Phira 的谱面链接或输入数字 ID".into());
                }
                return Self::parse_id(url.path().trim_end_matches('/').strip_prefix("/chart/").unwrap_or(""));
            }
            #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
            { return Err("请输入数字谱面 ID 或 #ID".into()); }
        }else{return Ok(None)};
        Self::parse_id(id)
    }
    fn parse_id(id:&str)->Result<Option<u32>,String>{
        id.parse::<u32>().ok().filter(|&x|x>0&&x<=i32::MAX as u32).map(Some)
            .ok_or_else(||"谱面 ID 应为正整数".into())
    }
}

#[derive(Debug,Default,Deserialize)]
pub struct Page {
    pub count:usize,
    pub results:Vec<Entry>,
}

#[cfg(test)]
mod tests;

