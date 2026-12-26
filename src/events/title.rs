//! SplashScene uses a world-space rectangular emitter, whereas SplashScene3
//! uses the TriFrame material and a diffuse shadow behind the logo.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    position: Vec2,
    size: f32,
    opacity: f32,
}

fn spot(seed:u64, serial:u32, age:f32)->Option<Spot> {
    let r=rand::RandGenerator::new();
    r.srand(seed.wrapping_add(serial as u64));
    let lifetime=r.gen_range(5.,8.);
    if !(0.0..lifetime).contains(&age){return None;}
    let size=r.gen_range(0.4,1.5);
    let start=vec2(r.gen_range(-15.,15.),r.gen_range(-7.,5.));
    let speed=vec2(r.gen_range(-0.2,0.2),r.gen_range(0.1,0.8));
    let mut position=start+speed*age;
    position.x*=(age*0.05).cos();
    // Three serialized alpha keys at 0, 18504/65535, 1.
    const PEAK:f32=18504./65535.;
    let u=age/lifetime;
    let opacity=(128./255.)*(u/PEAK).min((1.-u)/(1.-PEAK));
    Some(Spot{position,size,opacity})
}

// One filtered texture for all sizes. Keep the opaque core and cyan fringe
// together so a small spot does not turn into a thin ring or a hard polygon.
fn radial(shadow:bool)->Texture2D{
    const N:u16=192;
    let mut pixels=Vec::with_capacity(4*N as usize*N as usize);
    for j in 0..N{for i in 0..N{
        let xy=(vec2(i as f32,j as f32)+0.5)* (2./N as f32)-Vec2::ONE;
        let radius=xy.length();
        let rgba=if shadow{
            [0,0,0,(115.*(-4.7*radius*radius).exp()*(1.-smooth((radius-0.87)/0.13))) as u8]
        }else{
            let t=((radius-0.49)/0.42).clamp(0.,1.);
            let k=(1.-t).powi(2);
            let alpha=(1.-smooth((radius-0.49)/0.024))*0.19+0.81*k;
            [(146.+109.*k) as u8,(225.+30.*k) as u8,255,(255.*alpha) as u8]
        };
        pixels.extend_from_slice(&rgba);
    }}
    let tex=Texture2D::from_rgba8(N,N,&pixels);
    tex.set_filter(FilterMode::Linear);
    tex
}
thread_local!{
    static SPOT:Texture2D=radial(false);
    static SHADOW:Texture2D=radial(true);
}

pub(super) fn draw(n:u8,t:f32,seed:u64)->(f32,f32){
    let b=bounds();
    let x=b.center().x;
    let y=b.center().y-46.1/1.2;
    if n==3{
        bg("MainStory8_0Blur",0.40);
        TriGrid::Splash.draw(t,1.);
        let size=vec2(1054.4,386.1)/1.2;
        SHADOW.with(|tex|draw_texture_ex(tex,x-size.x*0.5,y-size.y*0.5,WHITE,
            DrawTextureParams{dest_size:Some(size),..Default::default()}));
    }else{
        bg("BG",0.55);
        // Three emissions per second, no prewarm. Reconstruct only live
        // particles from their birth index, without touching the song RNG.
        let unit=b.h/10.;
        let emitted=(t*3.).floor() as u32;
        SPOT.with(|tex|{
            for i in emitted.saturating_sub(24)..emitted{
                let Some(p)=spot(seed,i,t-(i+1) as f32/3.)else{continue;};
                let center=b.center()+p.position*vec2(unit,-unit);
                let d=p.size*unit;
                draw_texture_ex(tex,center.x-d*0.5,center.y-d*0.5,a(WHITE,p.opacity),
                    DrawTextureParams{dest_size:Some(Vec2::splat(d)),..Default::default()});
            }
        });
    }
    (x,y)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn each_spot_drifts_and_fades_without_resizing_or_wrapping(){
        let mut sizes=std::collections::HashSet::new();
        for i in 0..250{
            let start=spot(20,i,0.).unwrap();
            let next=spot(20,i,1.).unwrap();
            let near_end=spot(20,i,4.99).unwrap();
            assert_eq!(next,spot(20,i,1.).unwrap());
            assert_eq!(start.size,next.size);
            sizes.insert(start.size.to_bits());
            assert!(start.position.y<next.position.y);
            assert!(next.position.y<near_end.position.y);
            assert_eq!(start.opacity,0.);
            assert!((0.0..=128./255.).contains(&next.opacity));
            assert!(spot(20,i,8.).is_none());
        }
        assert!(sizes.len()>240);
    }
}
