//! Streams existing local recordings. No generated tones or external requests.
use crate::data::{Profile,resolve_audio};
use rodio::{ChannelCount,Decoder,DeviceSinkBuilder,MixerDeviceSink,Player,SampleRate,Source,cpal::BufferSize};
use std::{collections::HashMap, fs::{self,File}, io::Cursor, time::Duration, sync::Arc, path::Path};
use std::sync::atomic::{AtomicBool,Ordering};

/// A dry/wet crossfade on the song itself. Keep the low-pass warm even while
/// dry so that touching the field mid-note doesn't introduce a step.
struct NoiseFilter<S> {
    input:S,
    contact:Arc<AtomicBool>,
    low:Vec<f32>,
    channel:usize,
    rate:SampleRate,
    alpha:f32,
    phase:f32,
    wet:f32,
}
impl<S:Source> NoiseFilter<S> {
    fn alpha(rate:SampleRate)->f32 {
        1.-(-std::f32::consts::TAU*950./rate.get() as f32).exp()
    }
    fn new(input:S,contact:Arc<AtomicBool>)->Self {
        let rate=input.sample_rate();
        let low=vec![0.;input.channels().get() as usize];
        Self{input,contact,low,channel:0,rate,alpha:Self::alpha(rate),phase:0.,wet:0.}
    }
}
impl<S:Source> Iterator for NoiseFilter<S> {
    type Item=f32;
    fn next(&mut self)->Option<f32> {
        let sample=self.input.next()?;
        if self.channel==0 {
            // One envelope per interleaved frame. The game thread only sets
            // the target, so 35 ms attack and 85 ms release ignore render FPS.
            if self.rate!=self.input.sample_rate(){
                self.rate=self.input.sample_rate();
                self.alpha=Self::alpha(self.rate);
            }
            let channels=self.input.channels().get() as usize;
            if channels!=self.low.len(){self.low.resize(channels,0.);}
            let speed=if self.contact.load(Ordering::Relaxed){1./0.035}else{-1./0.085};
            self.phase=(self.phase+speed/self.rate.get() as f32).clamp(0.,1.);
            self.wet=self.phase*self.phase*(3.-2.*self.phase);
        }
        let low=&mut self.low[self.channel];
        *low+=self.alpha*(sample-*low);
        let out=sample+self.wet*(0.82 * *low-sample);
        self.channel+=1;
        if self.channel==self.low.len(){self.channel=0;}
        Some(out)
    }
    fn size_hint(&self)->(usize,Option<usize>){self.input.size_hint()}
}
impl<S:Source> Source for NoiseFilter<S> {
    fn current_span_len(&self)->Option<usize>{self.input.current_span_len()}
    fn channels(&self)->ChannelCount{self.input.channels()}
    fn sample_rate(&self)->SampleRate{self.input.sample_rate()}
    fn total_duration(&self)->Option<Duration>{self.input.total_duration()}
    fn try_seek(&mut self,pos:Duration)->Result<(),rodio::source::SeekError>{
        self.input.try_seek(pos)?;
        self.low.fill(0.);
        self.channel=0;
        self.phase=0.;
        self.wet=0.;
        Ok(())
    }
}

pub struct Audio {
    out:Option<MixerDeviceSink>,player:Option<Player>,
    contact:Option<Arc<AtomicBool>>,
    clips:HashMap<String,Arc<[u8]>>, playing:String,
    range:Option<(f32,f32)>, looped:bool, gain:f32, pub muted:bool,
}
pub fn local(name:&str)->String{
    let sfx=crate::data::media_path(&format!("assets/sfx/{name}.wav"));
    if Path::new(&sfx).exists(){sfx}else{resolve_audio(&format!("D:/Phigros/AudioClip/{name}.wav"))}
}
impl Audio {
    pub fn new(buffer:u32,muted:bool)->Self {
        let mut this=Self{out:None,player:None,contact:None,clips:HashMap::new(),playing:String::new(),
            range:None,looped:false,gain:0.6,muted};
        if !muted{
            this.reopen(buffer);
            for name in ["Tap1","Tap2","Tap3","Tap4","Tap5","Tap6","Tap7","Quit","HitSong0","HitSong1","HitSong2","CalibrationHit","openSaturnOS","songInfoShow","songInfoHide","Glitch","歌曲详情打开","歌曲详情关闭","收集品打开","收集品关闭","拼图单击选择图块","拼图拼单个图块","拼图拼最后一个图块","拼图弹出确认窗口音效","拼图点击继续故障音","拼图完成后环境音循环","文字浮现音效","输入密码音效","地图解锁","地图解锁(包含蓄力)","演绎转场音_1","演绎转场音_2 火车音效","演绎转场音_3 靴子","演绎转场音_4","课题组合成功音效","课题组开始游戏音效","openChapter9"]{
                if let Ok(bytes)=fs::read(local(name)){this.clips.insert(name.into(),bytes.into());}
            }
        }
        this
    }
    pub fn available(&self)->bool{self.out.is_some()}
    pub fn reopen(&mut self,buffer:u32)->bool {
        if self.muted {return false;}
        let sink=if buffer==0 {DeviceSinkBuilder::open_default_sink()}
          else {DeviceSinkBuilder::from_default_device().and_then(|s|s.with_buffer_size(BufferSize::Fixed(buffer)).open_stream())};
        match sink {
            Ok(mut sink)=>{sink.log_on_drop(false); self.stop(); self.out=Some(sink);true}
            Err(e)=>{eprintln!("Audio output: {e}");false}
        }
    }
    pub fn fx(&self,name:&str,gain:f32) {
        if let Some(out)=self.out.as_ref() && gain>0. {
            if let Some(data)=self.clips.get(name) {
                if let Ok(dec)=Decoder::new(Cursor::new(data.clone())){out.mixer().add(dec.amplify(gain));}
            }else if let Ok(file)=File::open(local(name)) && let Ok(dec)=Decoder::try_from(file){
                out.mixer().add(dec.amplify(gain));
            }
        }
    }
    pub fn play_clip(&self,clip:Arc<[u8]>,gain:f32){
        if let Some(out)=self.out.as_ref() && gain>0. && let Ok(d)=Decoder::new(Cursor::new(clip)){
            out.mixer().add(d.amplify(gain));
        }
    }
    pub fn skin_fx(&self,index:usize,gain:f32,fallback:Option<&str>){
        let clip=crate::skin::with_active(|s|s.and_then(|s|s.sound(index)));
        if let Some(clip)=clip {
            self.play_clip(clip,gain);
        }else if let Some(name)=fallback{self.fx(name,gain);}
    }
    pub fn stop(&mut self) {
        self.player=None;
        self.contact=None;
        self.playing.clear();self.looped=false;self.range=None;
    }
    pub fn bgm(&mut self,name:&str){
        if let Err(e)=self.start(&local(name),true,None){eprintln!("{e}");}
    }
    pub fn start(&mut self,path:&str,looped:bool,range:Option<(f32,f32)>)->Result<f32,String>{
        self.start_track(path,looped,range,false,false)
    }
    pub fn start_game(&mut self,path:&str,has_noise:bool)->Result<f32,String>{
        self.start_track(path,false,None,has_noise,false)
    }
    pub fn prepare_game(&mut self,path:&str,has_noise:bool)->Result<f32,String>{
        self.start_track(path,false,None,has_noise,true)
    }
    pub fn muffle(&self,active:bool){
        if let Some(contact)=&self.contact {contact.store(active,Ordering::Relaxed);}
    }
    fn start_track(&mut self,path:&str,looped:bool,range:Option<(f32,f32)>,has_noise:bool,paused:bool)->Result<f32,String>{
        self.stop();
        let path=resolve_audio(path);
        let mut dec=File::open(&path).map_err(|e|format!("无法读取音频 {path}  {e}"))
            .and_then(|file|Decoder::try_from(file).map_err(|e|format!("无法播放 {path}  {e}")))?;
        let length=dec.total_duration().unwrap_or_default().as_secs_f32();
        if let Some(out)=self.out.as_ref(){
            let player=Player::connect_new(out.mixer());
            if paused{player.pause();}
            player.set_volume(self.gain);
            if let Some((start,end))=range.filter(|(s,e)|s>=&0. && *e>*s+0.1) {
                dec.try_seek(Duration::from_secs_f32(start)).map_err(|e|format!("试听定位失败 {e}"))?;
                player.append(dec.take_duration(Duration::from_secs_f32(end-start)).fade_in(Duration::from_millis(300)));
            } else if has_noise {
                let contact=Arc::new(AtomicBool::new(false));
                player.append(NoiseFilter::new(dec,contact.clone()));
                self.contact=Some(contact);
            } else {player.append(dec);}
            self.player=Some(player);
        }
        self.playing=path; self.range=range; self.looped=looped;
        Ok(length)
    }
    pub fn tick(&mut self,cfg:&Profile,gain:f32) {
        self.gain=(cfg.music*gain).clamp(0.,1.);
        if let Some(p)=&self.player {
            p.set_volume(self.gain);
            if p.empty() && self.looped {
                let _=self.start(&self.playing.clone(),true,self.range);
            }
        }
    }
    pub fn pause(&self,pause:bool){
        if pause {self.muffle(false);}
        if let Some(p)=&self.player { if pause {p.pause()} else {p.play()} }
    }
    pub fn pos(&self)->Option<f32>{
        self.player.as_ref().filter(|p|!p.empty()).map(|p|p.get_pos().as_secs_f32())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_contact_filters_only_the_song_and_preserves_frames(){
        // Alternating left channel, constant right. Any channel bleed puts
        // a ripple on the right while the low-pass suppresses the left.
        let wave:Vec<_>=(0..9600).flat_map(|i|[if i%2==0{1.}else{-1.},0.25]).collect();
        let input=rodio::buffer::SamplesBuffer::new(2.try_into().unwrap(),48000.try_into().unwrap(),wave.clone());
        let mut audio=Audio::new(0,true);
        let contact=Arc::new(AtomicBool::new(false));
        audio.contact=Some(contact.clone());
        let mut filter=NoiseFilter::new(input,contact);
        assert_eq!(filter.total_duration(),Some(Duration::from_millis(200)));
        let mut output=filter.by_ref().take(960).collect::<Vec<_>>();
        audio.muffle(true);
        output.extend(filter.by_ref().take(7680));
        audio.pause(true);
        output.extend(filter);
        assert_eq!(output.len(),wave.len());
        assert_eq!(output[..960],wave[..960]);
        assert!((output[960]-wave[960]).abs()<0.001);
        for pair in output[4800..8640].chunks_exact(2){
            assert!(pair[0].abs()<0.1);
            assert!((pair[1]-0.25*0.82).abs()<0.0001);
        }
        assert!((output[8640].abs()-output[8638].abs()).abs()<0.001);
        assert_eq!(output[17280..],wave[17280..]);
        audio.stop();
        assert!(audio.contact.is_none());
    }
}

