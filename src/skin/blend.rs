//! PNG stores straight alpha. Associate RGB before texture filtering, then
//! composite once with Porter–Duff "over", including the destination alpha.
use macroquad::{prelude::*, window::miniquad::{Backend,BlendFactor,BlendState,BlendValue,Equation}};

const VERTEX:&str=r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
uniform mat4 Model;
uniform mat4 Projection;
varying highp vec2 uv;
varying lowp vec4 tint;
void main() {
    uv=texcoord;
    tint=color0/255.0;
    gl_Position=Projection*Model*vec4(position,1.0);
}"#;
const FRAGMENT:&str=r#"#version 100
precision mediump float;
varying highp vec2 uv;
varying lowp vec4 tint;
uniform sampler2D Texture;
void main() {
    gl_FragColor=texture2D(Texture,uv)*vec4(tint.rgb,1.0)*tint.a;
}"#;
const METAL:&str=r#"
#include <metal_stdlib>
using namespace metal;
struct Uniforms { float4x4 Model; float4x4 Projection; };
struct Inputs {
    float3 pos [[attribute(0)]];
    float2 uv [[attribute(1)]];
    float4 color [[attribute(2)]];
};
struct Out { float4 pos [[position]]; float2 uv; float4 tint; };
vertex Out vertexShader(Inputs in [[stage_in]], constant Uniforms& m [[buffer(0)]]) {
    Out out;
    out.pos=m.Model*m.Projection*float4(in.pos,1);
    out.tint=in.color/255.0;
    out.uv=in.uv;
    return out;
}
fragment float4 fragmentShader(Out in [[stage_in]],texture2d<float> tex [[texture(0)]],sampler smp [[sampler(0)]]) {
    return tex.sample(smp,in.uv)*float4(in.tint.rgb,1.0)*in.tint.a;
}
"#;

fn create()->Option<Material>{
    // Called only while uploading or drawing a skin on the graphics thread.
    let backend=unsafe{get_internal_gl().quad_context.info().backend};
    let shader=match backend{
        Backend::Metal=>ShaderSource::Msl{program:METAL},
        Backend::OpenGl=>ShaderSource::Glsl{vertex:VERTEX,fragment:FRAGMENT},
    };
    let over=BlendState::new(Equation::Add,BlendFactor::One,BlendFactor::OneMinusValue(BlendValue::SourceAlpha));
    load_material(shader,MaterialParams{
        pipeline_params:PipelineParams{color_blend:Some(over),alpha_blend:Some(over),..Default::default()},
        ..Default::default()
    }).map_err(|e|eprintln!("Skin blending unavailable, using straight RGBA: {e}")).ok()
}

thread_local!{static MATERIAL:Option<Material>=create();}

fn premultiply(bytes:&mut [u8]){
    for pix in bytes.chunks_exact_mut(4){
        let alpha=pix[3] as u16;
        if alpha!=255{
            for c in &mut pix[..3]{*c=((*c as u16*alpha+127)/255) as u8;}
        }
    }
}

pub(super) fn prepare(image:&mut image::RgbaImage){
    if MATERIAL.with(Option::is_some){premultiply(image.as_mut());}
}

pub(crate) fn draw(draw:impl FnOnce()){
    MATERIAL.with(|mat|{
        let Some(material)=mat else{return draw();};
        gl_use_material(material);
        draw();
        gl_use_default_material();
    });
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn transparent_texels_do_not_tint_filtered_edges(){
        let mut pixels=[17,31,93,0, 200,100,50,128, 200,100,50,255];
        premultiply(&mut pixels);
        assert_eq!(pixels,[0,0,0,0, 100,50,25,128, 200,100,50,255]);
        // A half-covered texel, drawn at 50% opacity over bright opaque art.
        let sample=|i| (pixels[i] as f32+pixels[i+8] as f32)*0.5;
        let alpha=sample(3)*0.5/255.;
        assert_eq!(sample(0)*0.5+240.*(1.-alpha),230.);
        assert_eq!(alpha+1.*(1.-alpha),1.);
    }
}
