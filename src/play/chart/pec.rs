//! PhiEdit text input. Convert commands to the same beat-space model used by
//! RPE before the shared BPM conversion, floor integration and mirror pass.
use super::*;
use std::collections::BTreeMap;

fn number(s:&str)->Result<f64,String>{
    s.parse::<f64>().ok().filter(|v|v.is_finite()&&v.abs()<=1e10).ok_or_else(||"数值无效".into())
}
fn field(a:&[&str],i:usize)->Result<f64,String>{number(a.get(i).ok_or("参数不完整")?)}
fn beat(x:f64)->[f64;3]{[x,0.,1.]}
fn key(start:f64,end:f64,value:f32,easing:i32)->RpeEvent{
    RpeEvent{
        start_time:beat(start),end_time:beat(end),start:value,end:value,
        easing_type:easing,easing_left:0.,easing_right:1.,bezier:0,bezier_points:[0.;4],
    }
}
#[derive(Default)]
struct Track{
    layer:RpeLayer,
    notes:Vec<RpeNote>,
}
fn complete(events:&mut Option<Vec<RpeEvent>>,mut last:f32){
    let Some(events)=events else{return};
    events.sort_by(|a,b|a.end_time[0].total_cmp(&b.end_time[0]).then(a.start_time[0].total_cmp(&b.start_time[0])));
    let mut until=f64::NEG_INFINITY;
    for e in events{
        e.start_time[0]=e.start_time[0].max(until);
        if e.start_time[0]<e.end_time[0]{e.start=last;}
        last=e.end;
        until=e.end_time[0];
    }
}

/// A negative PEC alpha command can limit note visibility in tenths of
/// a beat. Count across tempo changes, including a possible pickup.
pub(super) fn horizon(bpms:&[(f64,f64)],seconds:f32,ahead:f64)->f32{
    let mut remaining=f64::from(seconds);
    let mut beat=0.;
    for (i,&(_,bpm)) in bpms.iter().enumerate(){
        let end=bpms.get(i+1).map_or(f64::INFINITY,|b|b.0);
        let duration=(end-beat)*60./bpm;
        if remaining<=duration{
            beat+=remaining*bpm/60.;
            break;
        }
        remaining-=duration;
        beat=end;
    }
    beat_to_sec(bpms,beat+ahead,1.) as f32
}

pub(super) fn decode_text(text:&str)->Result<(Vec<Line>,Vec<Note>,f32),String>{
    let mut lines=text.lines().enumerate().map(|(i,s)|(i+1,s.trim())).filter(|(_,s)|!s.is_empty());
    let offset=number(lines.next().ok_or("谱面为空")?.1).map_err(|_|"不支持的谱面格式")?-150.;
    let mut tracks=BTreeMap::<u32,Track>::new();
    let mut bpm_list=Vec::new();
    let mut last_note=None::<u32>;
    for (line,s) in lines{
        let v:Vec<_>=s.split_whitespace().take(20).collect();
        let command=v[0];
        let mut parse=||->Result<(),String>{
            let get=|i|field(&v,i);
            if command=="bp"{
                bpm_list.push(RpeBpm{start_time:beat(get(1)?),bpm:get(2)?});return Ok(());
            }
            if matches!(command,"#"|"&"){
                let n=last_note.and_then(|id|tracks.get_mut(&id)) .and_then(|t|t.notes.last_mut()).ok_or("修饰符前没有音符")?;
                if command=="#"{n.speed=get(1)? as f32;}else{n.size=get(1)? as f32;}
                return Ok(());
            }
            let id=v.get(1).and_then(|s|s.parse::<u32>().ok()).ok_or("缺少判定线编号")?;
            if tracks.len()>8192{return Err("判定线过多".into());}
            let track=tracks.entry(id).or_default();
            let layer=&mut track.layer;
            let start=get(2)?;
            let animate=matches!(command,"cm"|"cr"|"cf");
            let end=if animate{get(3)?}else{start};
            let idx=3+usize::from(animate);
            match command {
                "n1"|"n2"|"n3"|"n4"=>{
                    let hold=command=="n2";
                    let p=3+usize::from(hold);
                    let mut note=RpeNote{
                        kind:(command.as_bytes()[1]-b'0') as i32,start_time:beat(start),
                        end_time:if hold{Some(beat(get(3)?))}else{None},
                        position_x:get(p)? as f32*RPE_WIDTH/2048.,above:get(p+1)? as i32,is_fake:get(p+2)? as i32,
                        speed:1.,size:1.,alpha:None,visible_time:None,y_offset:0.,tint:None,
                    };
                    for pair in v[p+3..].chunks_exact(2){
                        match pair[0]{"#"=>note.speed=number(pair[1])? as f32,"&"=>note.size=number(pair[1])? as f32,_=>{}}
                    }
                    track.notes.push(note);last_note=Some(id);
                }
                "cv"=>layer.speed_events.get_or_insert_default().push(key(start,start,get(3)? as f32*RPE_HEIGHT/1400.,1)),
                "cp"|"cm"=>{
                    let easing=if animate{get(6)? as i32}else{1};
                    let x=(get(idx)? as f32/2048.-0.5)*RPE_WIDTH;
                    let y=(get(idx+1)? as f32/1400.-0.5)*RPE_HEIGHT;
                    layer.move_x_events.get_or_insert_default().push(key(start,end,x,easing));
                    layer.move_y_events.get_or_insert_default().push(key(start,end,y,easing));
                }
                "cd"|"cr"=>{
                    let easing=if animate{get(5)? as i32}else{1};
                    layer.rotate_events.get_or_insert_default().push(key(start,end,get(idx)? as f32,easing));
                }
                "ca"|"cf"=>{
                    let alpha=get(idx)? as f32;
                    let alpha=if alpha<0.{alpha}else{alpha/255.};
                    layer.alpha_events.get_or_insert_default().push(key(start,end,alpha,1));
                }
                _=>return Err("未知 PEC 指令".into())
            }
            Ok(())
        };
        parse().map_err(|e|format!("PEC 第 {line} 行  {e}"))?;
    }
    if bpm_list.is_empty(){return Err("PEC 缺少 BPM".into());}
    let judge_line_list=tracks.into_values().map(|mut t|{
        complete(&mut t.layer.move_x_events,0.);complete(&mut t.layer.move_y_events,0.);
        complete(&mut t.layer.rotate_events,0.);complete(&mut t.layer.alpha_events,1.);
        RpeLine{father:-1,rotate_with_father:false,bpm_factor:1.,notes:Some(t.notes),event_layers:Some(vec![Some(t.layer)]),
            is_cover:1, z_order:0,attach_ui:None,extended:None,controls:Controls::default()}
    }).collect();
    decode_rpe(RpeChart{meta:RpeMeta{offset,..Default::default()},bpm_list,judge_line_list,
        block_area_list:None,noise_area_options:Default::default()},false,true)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn text_pec_handles_modifiers_and_bpm_changes(){
        let (lines,n,offset)=decode_text("175\nbp 0 120\nbp 4 60\ncp 3 0 1024 700\ncm 3 1 3 2048 700 1\ncv 3 0 7\ncv 3 4 14\nn1 3 2 -512 1 0\n# 1.5\n& 0.75\nn2 3 4 5 0 0 0 # 2 & 2\nn3 3 7 0 1 1\nn4 3 8 0 0 0").unwrap();
        assert!((offset-0.025).abs()<0.00001);
        assert_eq!(n[0].time,1.);assert_eq!(n[0].speed,1.5);assert_eq!(n[0].x,-400.);
        assert_eq!(n[0].width,0.75);assert_eq!(n[1].width,2.);
        assert_eq!(lines[0].at(1.,None).origin.x,1200.);
        assert_eq!(n[1].end,3.);assert_eq!(n[1].tail_floor,Some(4.));
        assert!(n[2].decorative);assert_eq!(n[3].time,6.);
        assert!(decode_text("150\nbp 0 180\nn2 0 1").is_err());
    }
}

