//! One GPU pass over the background. RGB is line / halo / face data, not a
//! colour illustration. Menu and splash materials have different intensities.
use super::{bounds,texture};
use macroquad::{prelude::*, window::miniquad::{BlendFactor,BlendState,BlendValue,Equation}};

const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
uniform mat4 Model;
uniform mat4 Projection;
varying highp vec2 tex;
void main() {
    tex = texcoord;
    gl_Position = Projection * Model * vec4(position, 1.0);
}"#;

#[derive(Clone, Copy)]
pub enum TriGrid { Menu, Splash, Special }

fn create() -> Option<Material> {
    let shader = ShaderSource::Glsl {vertex: VERTEX, fragment: include_str!("trigrid.frag")};
    load_material(shader, MaterialParams {
        pipeline_params: PipelineParams {
            color_blend: Some(BlendState::new(Equation::Add,
                BlendFactor::Value(BlendValue::SourceAlpha),
                BlendFactor::OneMinusValue(BlendValue::SourceAlpha))),
            alpha_blend: Some(BlendState::new(Equation::Add,BlendFactor::One,
                BlendFactor::OneMinusValue(BlendValue::SourceAlpha))),
            ..Default::default()
        },
        uniforms: vec![
            UniformDesc::new("GridParams",UniformType::Float4),
            UniformDesc::new("Light",UniformType::Float4),
            UniformDesc::new("FaceColor",UniformType::Float3),
            UniformDesc::new("GlowColor",UniformType::Float3),
        ],
        ..Default::default()
    }).map_err(|e|eprintln!("TriGrid is unavailable on this GPU: {e}")).ok()
}
thread_local! {static MATERIAL:Option<Material>=create();}

impl TriGrid {
    pub fn draw(self,seconds:f32,opacity:f32) {
        if opacity<=0.001 {return;}
        MATERIAL.with(|material| {
            let Some(m)=material else{return};
            let phase=(seconds*1.6).rem_euclid(std::f32::consts::TAU);
            let normal=vec3(0.702,0.9449554,1.);
            let ice=vec3(0.383,0.8843222,1.);
            let (bias,grid,light,face,glow)=match self {
                Self::Menu=>(0.018,0.40,vec4(0.20,2.55,0.09,0.90),normal,ice),
                Self::Splash=>(0.057,0.35,vec4(0.20,6.5,0.09,0.90),normal,ice),
                Self::Special=>(0.018,0.20,vec4(0.78,13.95,0.078,0.97),
                    vec3(0.089,0.,1.),vec3(0.386,0.384,1.))
            };
            m.set_uniform("GridParams",vec4(phase,opacity,bias,grid));
            m.set_uniform("Light",light);
            m.set_uniform("FaceColor",face);
            m.set_uniform("GlowColor",glow);
            let tile=texture("TriGridBase");
            gl_use_material(m);
            let b=bounds();
            draw_texture_ex(&tile,b.x,b.y,WHITE,DrawTextureParams{dest_size:Some(vec2(b.w,b.h)),..Default::default()});
            gl_use_default_material();
        });
    }
}
