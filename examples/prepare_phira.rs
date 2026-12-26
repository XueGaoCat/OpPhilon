//! Original, deterministic chapter art. Run with --replace to regenerate.
use image::{Rgb,RgbImage,imageops};
use std::{f32::consts::PI,path::Path};

type C=[f32;3];
fn mix(a:C,b:C,v:f32)->C{
    let v=v.clamp(0.,1.);
    std::array::from_fn(|i|a[i]+(b[i]-a[i])*v)
}
fn rand(x:i32,y:i32)->f32{
    let mut v=(x as u32).wrapping_mul(23541)^(y as u32).wrapping_mul(3999871);
    v^=v>>16;v=v.wrapping_mul(0x7feb352d);v^=v>>15;v=v.wrapping_mul(0x846ca68b);
    (v^(v>>16)) as f32/u32::MAX as f32
}
fn noise(x:f32,y:f32)->f32{
    let (a,b)=(x.floor() as i32,y.floor() as i32);
    let (u,v)=(x-x.floor(),y-y.floor());
    let u=u*u*(3.-2.*u);let v=v*v*(3.-2.*v);
    (rand(a,b)*(1.-u)+rand(a+1,b)*u)*(1.-v)+(rand(a,b+1)*(1.-u)+rand(a+1,b+1)*u)*v
}
fn cloud(x:f32,y:f32)->f32 {
    noise(x,y)*0.54+noise(x*2.1,y*2.1)*0.25+noise(x*4.2,y*4.2)*0.13+noise(x*8.8,y*8.8)*0.08
}
fn mountain(x:f32,layer:i32)->f32{
    let t=layer as f32;
    let slow=[0.053,0.066,0.092,0.144,0.12][layer as usize];
    let shift=if layer%2==0{0.52}else{0.45};
    let f=(x-shift).abs()*1.9;
    let mut d=0.61+0.075*t-slow*f*(2.+t*0.33);
    let mut size=2.8;
    for _ in 0..8{
        let p=x*size;
        let k=p.floor() as i32;
        let u=p-k as f32;
        let val=rand(k,layer+261)*(1.-u)+rand(k+1,layer+261)*u;
        d+=(val-0.5)*0.35/size.powf(0.76);
        size*=2.36;
    }
    d
}
fn pixel(x:f32,y:f32,ridges:&[f32;5])->C{
    let dx=(x-0.535)*1.6;
    let dy=y-0.445;
    let dist=dx.hypot(dy);
    let stripe=(y+x*0.10)*22.;
    let w=cloud(x*4.3,stripe*0.48);
    let mut sky=mix([9.,22.,58.],[68.,157.,181.],y*2.15+w*0.12);
    sky=mix(sky,[253.,177.,130.],1.-(y-0.6).abs()*5.);
    sky=mix(sky,[255.,220.,158.],0.72*(-dist*5.).exp());
    let cloud=cloud(x*5.1+10.,stripe*1.9+w);
    sky=mix(sky,[255.,204.,167.],(cloud-0.52)*1.8*(y*2.).min(1.));
    let mut c=mix(sky,[255.,249.,210.],(0.091-dist)*950.);
    let theta=dy.atan2(dx);
    for (r,s,angle) in [(0.178,0.00055,0.85),(0.185,0.00045,-0.1),(0.313,0.00045,-0.71)]{
        let d=(dist-r).abs();
        let arc=(theta+angle*PI).cos();
        c=mix(c,[255.,249.,205.],(1.-d/(s+0.0006)).max(0.)*(0.54+0.51*arc));
    }
    let band=dy*0.96+dx*0.28;
    let d=(dx.hypot(band*4.45)-0.258).abs();
    if band>0.||dist>0.091 {c=mix(c,[255.,245.,218.],(1.-d*530.).max(0.)*0.84);}
    if dy<0.02{
        let sx=x*66.;let sy=y*42.;
        let k=rand(sx as i32,sy as i32);
        if k>0.8{
            let a=(sx.fract()-0.5).abs();let b=(sy.fract()-0.5).abs();
            let star=if k>0.991{(a.min(b)*34.+a.max(b)*3.8).min(a.hypot(b)*11.)}else{a.hypot(b)*22.};
            c=mix(c,[239.,250.,255.],(1.-star).max(0.)*k*(1.-y*1.45));
        }
    }
    for (p,q,len) in [(0.67,0.182,0.11),(0.40,0.244,0.07),(0.74,0.279,0.055)]{
        let u=(x-p)/len;
        if (0.0..=1.).contains(&u){
            let h=(y-q+(x-p)*0.63).abs();
            c=mix(c,[246.,253.,255.],(1.-h*810.).max(0.)*(1.-u));
        }
    }
    for (k,base) in ridges.iter().enumerate(){
        let z=y-base;
        if z<0.{continue;}
        let shade=[[111.,118.,144.],[69.,102.,140.],[42.,77.,116.],[25.,52.,88.],[11.,27.,57.]][k];
        let fog=((z*12.).min(1.)*0.43+0.28*w)*(1.-k as f32*0.24);
        let bright=cloud1(x,y,k);
        c=mix(shade,[220.,190.,184.],fog);
        c=mix(c,[246.,213.,168.],(bright-0.62).max(0.)*(1.-z*13.).max(0.)*(1.-k as f32*0.2));
        if k==4 && z>0.033{c=mix(c,[4.,12.,31.],(z-0.033)*5.);}
    }
    let grain=(rand((x*1600.) as i32,(y*1000.) as i32)-0.5)*6.;
    c.map(|t|t+grain)
}
fn cloud1(x:f32,y:f32,k:usize)->f32{
    let dir=if x<0.51{-1.}else{1.};
    noise(x*196.+y*dir*73.,y*21.+k as f32*7.)*0.65+noise(x*47.+y*dir*21.,y*4.)*0.35
}
fn main()->Result<(),Box<dyn std::error::Error>>{
    let path=Path::new("assets/ui/Phira.png");
    if !path.exists()||std::env::args().any(|v|v=="--replace"){
        let mut art=RgbImage::new(1600,1000);
        for x in 0..art.width(){
            let u=x as f32/1600.;
            let heights=std::array::from_fn(|k|mountain(u,k as i32));
            for y in 0..art.height(){art.put_pixel(x,y,Rgb(pixel(u,y as f32/1000.,&heights).map(|v|v.clamp(0.,255.) as u8)));}
        }
        art.save(path)?;
    }
    image::open(path)?.resize_exact(256,160,imageops::FilterType::Triangle).blur(7.).save("assets/ui/PhiraBlur.png")?;
    Ok(())
}

