//! Phira chart-wide shader effects (`extra.json`).
//!
//! Effects are parsed while the chart loads on the worker thread and compiled
//! lazily by `ChartFxRenderer` on the render thread. The renderer snapshots
//! the current frame, flips the OpenGL snapshot into a top-down texture, then
//! chains the active shaders through two off-screen render targets. This keeps
//! custom Phira shaders compatible with their normal top-left `uv`.
use super::chart::Ease;
use macroquad::prelude::*;
use macroquad::window::miniquad::UniformType;
use serde_json::Value;
use std::{collections::HashSet, fs, path::Path};

const EXTRA_LIMIT:u64=1<<20;
const SHADER_LIMIT:u64=512<<10;

const SHADERS:&[(&str,&str)]=&[
    ("chromatic",include_str!("shaders/chromatic.glsl")),
    ("circleBlur",include_str!("shaders/circle_blur.glsl")),
    ("fisheye",include_str!("shaders/fisheye.glsl")),
    ("glitch",include_str!("shaders/glitch.glsl")),
    ("grayscale",include_str!("shaders/grayscale.glsl")),
    ("noise",include_str!("shaders/noise.glsl")),
    ("pixel",include_str!("shaders/pixel.glsl")),
    ("radialBlur",include_str!("shaders/radial_blur.glsl")),
    ("shockwave",include_str!("shaders/shockwave.glsl")),
    ("vignette",include_str!("shaders/vignette.glsl")),
];

#[derive(Clone,Debug,Default)]
pub(crate) struct ChartEffects{
    pub(crate) effects:Vec<EffectDef>,
}

#[derive(Clone,Debug)]
pub(crate) struct EffectDef{
    start:f32,
    end:f32,
    global:bool,
    source:String,
    vars:Vec<VarDef>,
}

#[derive(Clone,Copy,Debug)]
enum ShaderValue{Float(f32),Vec2(Vec2),Color(Color)}
impl ShaderValue{
    fn kind(self)->UniformType{
        match self{Self::Float(_)=>UniformType::Float1,Self::Vec2(_)=>UniformType::Float2,Self::Color(_)=>UniformType::Float4}
    }
    fn lerp(self,other:Self,t:f32)->Self{
        match (self,other){
            (Self::Float(a),Self::Float(b))=>Self::Float(a+(b-a)*t),
            (Self::Vec2(a),Self::Vec2(b))=>Self::Vec2(a+(b-a)*t),
            (Self::Color(a),Self::Color(b))=>Self::Color(Color::new(
                a.r+(b.r-a.r)*t,a.g+(b.g-a.g)*t,a.b+(b.b-a.b)*t,a.a+(b.a-a.a)*t)),
            _=>self,
        }
    }
    fn set(self,material:&Material,name:&str){
        match self{
            Self::Float(value)=>{material.set_uniform(name,value);}
            Self::Vec2(value)=>{material.set_uniform(name,value);}
            Self::Color(value)=>{material.set_uniform(name,value);}
        }
    }
}

#[derive(Clone,Debug)]
struct AnimEvent{
    start:f32,
    end:f32,
    start_value:ShaderValue,
    end_value:ShaderValue,
    ease:Ease,
}

#[derive(Clone,Debug)]
struct VarDef{
    name:String,
    fixed:Option<ShaderValue>,
    events:Vec<AnimEvent>,
}
impl VarDef{
    fn value(&self,time:f32)->Option<ShaderValue>{
        if self.events.is_empty(){return self.fixed;}
        let mut previous=None;
        for event in &self.events{
            if time<event.start{
                return previous.or(Some(event.start_value));
            }
            if time<=event.end{
                let span=event.end-event.start;
                let u=if span>1e-7{(time-event.start)/span}else{1.};
                return Some(event.start_value.lerp(event.end_value,event.ease.apply(u)));
            }
            previous=Some(event.end_value);
        }
        previous
    }
}

#[derive(Clone,Debug)]
struct BpmMap{
    /// (absolute beat, time in seconds, bpm)
    entries:Vec<(f64,f64,f64)>,
}
impl BpmMap{
    fn new(value:&Value)->Self{
        let mut entries=Vec::new();
        if let Some(bpm)=value.as_f64(){
            entries.push((0.,0.,bpm));
        }else if let Some(list)=value.as_array(){
            for item in list{
                let Some(beats)=item.get("time").and_then(triple_beats)else{continue;};
                let Some(bpm)=item.get("bpm").and_then(|v|v.as_f64()).filter(|v|v.is_finite()&&*v>0.)else{continue;};
                entries.push((beats,0.,bpm));
            }
        }
        if entries.is_empty(){entries.push((0.,0.,120.));}
        entries.sort_by(|a,b|a.0.total_cmp(&b.0));
        let mut time=0.;
        for i in 0..entries.len(){
            if i>0{
                let previous=entries[i-1];
                time+=((entries[i].0-previous.0).max(0.)*60./previous.2.max(1e-6)).max(0.);
            }
            entries[i].1=time;
        }
        Self{entries}
    }
    fn seconds(&self,beats:f64)->f32{
        let mut index=0;
        for (i,entry) in self.entries.iter().enumerate(){
            if entry.0<=beats+1e-9{index=i;}else{break;}
        }
        let (start,time,bpm)=self.entries[index];
        (time+(beats-start)*60./bpm.max(1e-6)) as f32
    }
    fn effect_time(&self,value:&Value)->Option<f32>{
        triple_beats(value).map(|beats|self.seconds(beats))
    }
}

fn triple_beats(value:&Value)->Option<f64>{
    let values=value.as_array()?;
    if values.len()!=3{return None;}
    let bar=values[0].as_f64()?;
    let numerator=values[1].as_f64()?;
    let denominator=values[2].as_f64()?;
    if denominator==0.{return None;}
    Some(bar+numerator/denominator)
}

fn value_kind(value:&Value)->Option<u8>{
    if value.is_number(){return Some(1);}
    let array=value.as_array()?;
    match array.len(){2 if array.iter().all(|v|v.is_number())=>Some(2),4 if array.iter().all(|v|v.is_number())=>Some(4),_=>None}
}

fn color_from_floats(values:[f32;4])->Color{
    let scale=if values.iter().any(|v|*v>1.0001){1./255.}else{1.};
    Color::new(values[0]*scale,values[1]*scale,values[2]*scale,values[3]*scale)
}

fn parse_typed(value:&Value,kind:u8)->Option<ShaderValue>{
    match kind{
        1=>Some(ShaderValue::Float(value.as_f64()? as f32)),
        2=>{
            let array=value.as_array()?;
            Some(ShaderValue::Vec2(vec2(array.first()?.as_f64()? as f32,array.get(1)?.as_f64()? as f32)))
        }
        4=>{
            let array=value.as_array()?;
            Some(ShaderValue::Color(color_from_floats([
                array.first()?.as_f64()? as f32,array.get(1)?.as_f64()? as f32,
                array.get(2)?.as_f64()? as f32,array.get(3)?.as_f64()? as f32,
            ])))
        }
        _=>None,
    }
}

fn parse_var(value:&Value,bpm:&BpmMap)->Option<VarDef>{
    if value.is_number(){return Some(VarDef{name:String::new(),fixed:Some(parse_typed(value,1)?),events:Vec::new()});}
    let array=value.as_array()?;
    if array.is_empty(){return None;}
    if !array[0].is_object(){
        let kind=value_kind(value)?;
        return Some(VarDef{name:String::new(),fixed:Some(parse_typed(value,kind)?),events:Vec::new()});
    }
    let kind=array.first()?.get("start").and_then(value_kind)?;
    let mut events=Vec::new();
    for item in array{
        let start_value=parse_typed(item.get("start")?,kind)?;
        let end_value=parse_typed(item.get("end")?,kind)?;
        let start_time=item.get("startTime").and_then(|v|triple_beats(v)).unwrap_or(0.);
        let end_time=item.get("endTime").and_then(|v|triple_beats(v)).unwrap_or(start_time);
        let start=bpm.seconds(start_time);
        let end=bpm.seconds(end_time).max(start);
        let easing=item.get("easingType").and_then(|v|v.as_i64()).unwrap_or(1) as i32;
        let left=item.get("easingLeft").and_then(|v|v.as_f64()).unwrap_or(0.) as f32;
        let right=item.get("easingRight").and_then(|v|v.as_f64()).unwrap_or(1.) as f32;
        events.push(AnimEvent{start,end,start_value,end_value,ease:Ease::new(easing,left,right,&[0.;4],false)});
    }
    events.sort_by(|a,b|a.start.total_cmp(&b.start));
    Some(VarDef{name:String::new(),fixed:None,events})
}

fn parse_vars(value:&Value,bpm:&BpmMap)->Vec<VarDef>{
    let mut vars=Vec::new();
    let Some(map)=value.as_object()else{return vars;};
    for (name,value) in map{
        if let Some(mut var)=parse_var(value,bpm){
            var.name=name.clone();
            vars.push(var);
        }
    }
    vars
}

fn parse_defaults(source:&str)->Vec<(String,ShaderValue)>{
    let mut defaults=Vec::new();
    for line in source.lines(){
        let line=line.trim();
        let Some(decl)=line.strip_prefix("uniform ")else{continue;};
        let Some((decl,comment))=decl.split_once(';')else{continue;};
        let Some(comment)=comment.trim_start().strip_prefix("//")else{continue;};
        let Some(start)=comment.find('%')else{continue;};
        let rest=&comment[start+1..];
        let Some(end)=rest.find('%')else{continue;};
        let default=rest[..end].trim();
        let tokens:Vec<_>=decl.split_whitespace()
            .filter(|word|!matches!(*word,"highp"|"mediump"|"lowp")).collect();
        if tokens.len()<2{continue;}
        let kind=tokens[tokens.len()-2];
        let name=tokens[tokens.len()-1];
        if name.contains('[')||name=="time"||name=="screenSize"||name=="UVScale"{continue;}
        let numbers:Vec<f32>=default.split(',').filter_map(|v|v.trim().parse::<f32>().ok()).collect();
        let parsed=match kind{
            "float" if numbers.len()==1=>Some(ShaderValue::Float(numbers[0])),
            "vec2" if numbers.len()==2=>Some(ShaderValue::Vec2(vec2(numbers[0],numbers[1]))),
            "vec4" if numbers.len()==4=>Some(ShaderValue::Color(Color::new(numbers[0],numbers[1],numbers[2],numbers[3]))),
            _=>None,
        };
        if let Some(parsed)=parsed{defaults.push((name.to_owned(),parsed));}
    }
    defaults
}

fn builtin(name:&str)->Option<&'static str>{
    SHADERS.iter().find(|(key,_)|*key==name).map(|(_,source)|*source)
}

fn safe_relative(path:&str)->Option<String>{
    let path=path.trim().replace('\\',"/");
    let mut parts=Vec::new();
    for part in path.split('/'){
        if part==".."{return None;}
        if !matches!(part,""|"."){parts.push(part);}
    }
    if parts.is_empty(){None}else{Some(parts.join("/"))}
}

fn read_shader(dir:&Path,path:&str)->Option<String>{
    let clean=safe_relative(path.trim_start_matches('/'))?;
    for candidate in [dir.join("fx").join(&clean),dir.join(&clean)]{
        let Ok(meta)=fs::metadata(&candidate)else{continue;};
        if !meta.is_file()||meta.len()==0||meta.len()>SHADER_LIMIT{continue;}
        if let Ok(bytes)=fs::read(&candidate){
            return Some(String::from_utf8_lossy(bytes.strip_prefix(&[239,187,191]).unwrap_or(&bytes)).into_owned());
        }
    }
    None
}

fn parse_extra_text(text:&str,shader_loader:&dyn Fn(&str)->Option<String>)->ChartEffects{
    let bytes=text.as_bytes().strip_prefix(&[239,187,191]).unwrap_or(text.as_bytes());
    let Ok(root)=serde_json::from_slice::<Value>(bytes)else{
        eprintln!("Phira extra.json: invalid JSON");
        return ChartEffects::default();
    };
    let bpm=BpmMap::new(root.get("bpm").unwrap_or(&Value::Null));
    let mut effects=Vec::new();
    for item in root.get("effects").and_then(|v|v.as_array()).into_iter().flatten(){
        let Some(start)=item.get("start").and_then(|v|bpm.effect_time(v))else{continue;};
        let Some(end)=item.get("end").and_then(|v|bpm.effect_time(v))else{continue;};
        if end<=start{continue;}
        let Some(name)=item.get("shader").and_then(|v|v.as_str())else{continue;};
        let source=if let Some(path)=name.strip_prefix('/'){
            shader_loader(path)
        }else{builtin(name).map(str::to_owned)};
        let Some(source)=source else{
            eprintln!("Phira effect: unknown shader {name}");
            continue;
        };
        let vars=item.get("vars").map(|v|parse_vars(v,&bpm)).unwrap_or_default();
        effects.push(EffectDef{
            start,end,global:item.get("global").and_then(|v|v.as_bool()).unwrap_or(false),
            source,vars,
        });
    }
    ChartEffects{effects}
}

pub(crate) fn load_for(dir:&Path)->ChartEffects{
    let path=dir.join("extra.json");
    let Ok(meta)=fs::metadata(&path)else{return ChartEffects::default();};
    if !meta.is_file()||meta.len()==0||meta.len()>EXTRA_LIMIT{return ChartEffects::default();}
    let bytes=match fs::read(&path){Ok(bytes)=>bytes,Err(_)=>return ChartEffects::default()};
    let bytes=bytes.strip_prefix(&[239,187,191]).unwrap_or(&bytes);
    let text=String::from_utf8_lossy(bytes);
    parse_extra_text(&text,&|shader|read_shader(dir,shader))
}

#[derive(Clone)]
struct CompiledEffect{
    start:f32,
    end:f32,
    global:bool,
    material:Material,
    defaults:Vec<(String,ShaderValue)>,
    vars:Vec<VarDef>,
}
impl CompiledEffect{
    fn apply(&self,input:Texture2D,time:f32,width:f32,height:f32){
        for (name,value) in &self.defaults{
            value.set(&self.material,name);
        }
        for var in &self.vars{
            if let Some(value)=var.value(time){
                value.set(&self.material,&var.name);
            }
        }
        self.material.set_uniform("time",time);
        self.material.set_uniform("screenSize",vec2(width,height));
        self.material.set_uniform("UVScale",vec2(1.,1.));
        self.material.set_texture("screenTexture",input);
        gl_use_material(&self.material);
        draw_rectangle(0.,0.,width,height,WHITE);
        gl_use_default_material();
    }
}

fn compile(effect:&EffectDef)->Option<CompiledEffect>{
    let defaults=parse_defaults(&effect.source);
    let mut uniforms=Vec::new();
    let mut seen=HashSet::new();
    let mut add=|name:&str,kind:UniformType|{
        if seen.insert(name.to_owned()){uniforms.push(UniformDesc::new(name,kind));}
    };
    add("time",UniformType::Float1);
    add("screenSize",UniformType::Float2);
    add("UVScale",UniformType::Float2);
    for (name,value) in &defaults{
        if effect.vars.iter().any(|var|var.name==*name){continue;}
        add(name,value.kind());
    }
    for var in &effect.vars{
        let kind=if let Some(fixed)=var.fixed{fixed.kind()}
            else if let Some(event)=var.events.first(){event.start_value.kind()}
            else{continue;};
        add(&var.name,kind);
    }
    let material=load_material(ShaderSource::Glsl{vertex:VERTEX,fragment:&effect.source},MaterialParams{
        uniforms,textures:vec!["screenTexture".into()],..Default::default()
    }).map_err(|error|eprintln!("Phira shader compile failed: {error}")).ok()?;
    Some(CompiledEffect{start:effect.start,end:effect.end,global:effect.global,material,defaults,vars:effect.vars.clone()})
}

const VERTEX:&str=r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying vec2 uv;
uniform mat4 Model;
uniform mat4 Projection;
uniform vec2 UVScale;
void main(){
    gl_Position=Projection*Model*vec4(position,1.0);
    uv=(texcoord-0.5)*UVScale+0.5;
}"#;

struct Targets{
    size:(u32,u32),
    snapshot:Option<RenderTarget>,
    a:Option<RenderTarget>,
    b:Option<RenderTarget>,
}
impl Targets{
    fn ensure(&mut self,width:u32,height:u32){
        if self.size==(width,height)&&self.snapshot.is_some(){return;}
        self.size=(width,height);
        self.snapshot=Some(render_target(width,height));
        self.a=Some(render_target(width,height));
        self.b=Some(render_target(width,height));
        for target in [self.snapshot.as_ref(),self.a.as_ref(),self.b.as_ref()].into_iter().flatten(){
            target.texture.set_filter(FilterMode::Linear);
        }
    }
}

pub(crate) struct ChartFxRenderer{
    effects:Vec<CompiledEffect>,
    targets:Targets,
}
impl ChartFxRenderer{
    pub(crate) fn new(effects:&ChartEffects)->Self{
        Self{
            effects:effects.effects.iter().filter_map(compile).collect(),
            targets:Targets{size:(0,0),snapshot:None,a:None,b:None},
        }
    }
    pub(crate) fn apply(&mut self,time:f32,global:bool){
        let active:Vec<_>=self.effects.iter().filter(|effect|effect.global==global&&effect.start<=time&&time<effect.end).collect();
        if active.is_empty(){return;}
        let width=screen_width();
        let height=screen_height();
        if width<1.||height<1.{return;}
        let (width,height)=(width.round().max(1.) as u32,height.round().max(1.) as u32);
        self.targets.ensure(width,height);
        let snapshot=self.targets.snapshot.as_ref().unwrap().clone();
        let a=self.targets.a.as_ref().unwrap().clone();
        let b=self.targets.b.as_ref().unwrap().clone();
        let size=vec2(width as f32,height as f32);
        unsafe{get_internal_gl().flush();}
        snapshot.texture.grab_screen();
        set_camera(&effect_camera(size,Some(a.clone())));
        clear_background(BLACK);
        draw_texture_ex(&snapshot.texture,0.,0.,WHITE,DrawTextureParams{
            dest_size:Some(size),flip_y:true,..Default::default()
        });
        let mut input_is_a=true;
        for effect in active{
            let destination=if input_is_a{b.clone()}else{a.clone()};
            let input=if input_is_a{a.texture.clone()}else{b.texture.clone()};
            set_camera(&effect_camera(size,Some(destination)));
            effect.apply(input,time,size.x,size.y);
            input_is_a=!input_is_a;
        }
        let final_texture=if input_is_a{a.texture.clone()}else{b.texture.clone()};
        set_camera(&effect_camera(size,None));
        clear_background(BLACK);
        draw_texture_ex(&final_texture,0.,0.,WHITE,DrawTextureParams{
            dest_size:Some(size),..Default::default()
        });
        set_camera(&crate::ui::camera());
    }
}

fn effect_camera(size:Vec2,target:Option<RenderTarget>)->Camera2D{
    Camera2D{
        zoom:vec2(2./size.x,2./size.y),
        target:size*0.5,
        render_target:target,
        viewport:None,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests{
    use super::*;

    #[test]
    fn bpm_list_converts_effect_and_keyframe_times(){
        let extra=r#"{
            "bpm":[{"time":[0,0,1],"bpm":120},{"time":[1,0,1],"bpm":240}],
            "effects":[{
                "start":[3,0,1],"end":[4,0,1],"shader":"grayscale",
                "vars":{"factor":[{
                    "startTime":[1,0,1],"endTime":[3,0,1],
                    "easingType":1,"start":0.0,"end":1.0
                }]}
            }]
        }"#;
        let effects=parse_extra_text(extra,&|_|None);
        assert_eq!(effects.effects.len(),1);
        let effect=&effects.effects[0];
        // Beat 1 = 0.5s, beat 3 = 0.5 + 2*0.25 = 1.0s, beat 4 = 1.25s.
        assert!((effect.start-1.).abs()<1e-5);
        assert!((effect.end-1.25).abs()<1e-5);
        let var=&effect.vars[0];
        assert!((float_value(var.value(0.75).unwrap())-0.5).abs()<1e-5);
        assert!((float_value(var.value(1.1).unwrap())-1.0).abs()<1e-5);
    }

    #[test]
    fn shader_defaults_and_custom_shader_are_parsed(){
        let defaults=parse_defaults("uniform float power; // %0.01%\nuniform vec4 color; // %0.0, 0.0, 0.0, 1.0%\n");
        assert_eq!(defaults.len(),2);
        assert!(matches!(&defaults[0],(name,ShaderValue::Float(v)) if name=="power"&&(*v-0.01).abs()<1e-6));
        let extra=r#"{"bpm":120,"effects":[{"start":[0,0,1],"end":[1,0,1],"shader":"/fx/test.glsl"}]}"#;
        let effects=parse_extra_text(extra,&|path|{
            assert_eq!(path,"fx/test.glsl");
            Some("void main(){gl_FragColor=vec4(1.0);}".into())
        });
        assert_eq!(effects.effects.len(),1);
        assert_eq!(effects.effects[0].source,"void main(){gl_FragColor=vec4(1.0);}");
    }

    fn float_value(value:ShaderValue)->f32{
        if let ShaderValue::Float(value)=value{value}else{panic!("expected float")}
    }
}
