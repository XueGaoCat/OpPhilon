//! Local event video. Only the render thread creates and updates GPU textures.
use macroquad::prelude::*;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};

struct Frame {
    at: f32,
    width: u16,
    height: u16,
    rgba: Vec<u8>,
}

enum Packet {
    // The mobile stub never decodes frames; these variants are only constructed
    // on desktop where the Media Foundation backend runs.
    #[cfg_attr(not(windows), allow(dead_code))]
    Frame(Frame),
    #[cfg_attr(not(windows), allow(dead_code))]
    Finished(Result<f32, String>),
}

pub struct Video {
    frames: Receiver<Packet>,
    recycle: SyncSender<Vec<u8>>,
    pending: Option<Frame>,
    texture: Option<Texture2D>,
    finish: Option<Result<f32, String>>,
}

impl Video {
    /// Inspect decoded frames without creating a GPU texture or a window.
    #[cfg(windows)]
    pub fn inspect_frames(
        path: &str,
        mut visit: impl FnMut(f32, u16, u16, &[u8]) -> Result<(), String>,
    ) -> Result<f32, String> {
        let mut video = Self::open(path);
        if let Some(result) = video.finish.take() { return result; }
        loop {
            match video.frames.recv_timeout(std::time::Duration::from_secs(30))
                .map_err(|error| error.to_string())? {
                Packet::Frame(frame) => {
                    visit(frame.at, frame.width, frame.height, &frame.rgba)?;
                    let _ = video.recycle.try_send(frame.rgba);
                }
                Packet::Finished(result) => return result,
            }
        }
    }

    pub fn open(path: &str) -> Self {
        // Mobile has no Media Foundation decoder yet. Report the clip as
        // finished immediately so chapter transitions keep moving instead of
        // stalling on a decode error.
        #[cfg(not(windows))]
        {
            let _ = path;
            let (_output, frames) = sync_channel(1);
            let (recycle, _pool) = sync_channel(1);
            return Self { frames, recycle, pending: None, texture: None, finish: Some(Ok(0.0)) };
        }
        #[cfg(windows)]
        {
            // Limit both decoded and recycled buffers. Dropping a Video disconnects
            // the receiver and wakes the worker even if playback was paused.
            let (output, frames) = sync_channel(2);
            let (recycle, pool) = sync_channel(4);
            let path = crate::data::media_path(path);
            let worker = std::thread::Builder::new()
                .name("event-video".into())
                .spawn(move || {
                    let result = decode(&path, &output, pool);
                    let _ = output.send(Packet::Finished(result));
                });
            Self {
                frames,
                recycle,
                pending: None,
                texture: None,
                finish: worker.err().map(|e| Err(e.to_string())),
            }
        }
    }

    /// A future packet means every frame due at the last draw was consumed.
    pub fn caught_up(&self) -> bool {
        self.finish.is_some() || (self.texture.is_some() && self.pending.is_some())
    }
    /// Use the scene's playback clock, in seconds, so the video follows audio.
    pub fn draw(&mut self, time: f32) -> Result<bool, String> {
        let mut latest: Option<Frame> = None;
        while self.finish.is_none() {
            if self.pending.is_none() {
                match self.frames.try_recv() {
                    Ok(Packet::Frame(frame)) => self.pending = Some(frame),
                    Ok(Packet::Finished(result)) => {
                        self.finish = Some(result);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Err("视频解码线程已退出".into()),
                }
            }
            if self.pending.as_ref().is_some_and(|frame| frame.at > time) {
                break;
            }
            // Only upload the last due frame after a slow render or scene transition.
            if let Some(previous) = latest.take() {
                let _ = self.recycle.try_send(previous.rgba);
            }
            latest = self.pending.take();
        }
        if let Some(frame) = latest {
            let (w, h) = (frame.width, frame.height);
            match &self.texture {
                Some(t) if t.width() == w as f32 && t.height() == h as f32 => {
                    t.update_from_bytes(w.into(), h.into(), &frame.rgba);
                }
                _ => self.texture = Some(Texture2D::from_rgba8(w, h, &frame.rgba)),
            }
            let _ = self.recycle.try_send(frame.rgba);
        }
        if let Some(t) = &self.texture {
            let size = vec2(t.width(), t.height());
            let b = crate::ui::bounds();
            // Cover the complete logical canvas; the design 1600x900 result
            // is unchanged for the original 16:9 window.
            let dest = size * (b.w / size.x).max(b.h / size.y);
            let center = b.center();
            draw_texture_ex(
                t,
                center.x - dest.x / 2.0,
                center.y - dest.y / 2.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(dest),
                    ..Default::default()
                },
            );
        }
        match &self.finish {
            None => Ok(false),
            Some(Ok(end)) => Ok(time >= *end),
            Some(Err(error)) => Err(error.clone()),
        }
    }
}

// Mobile opens finish instantly in `Video::open`; the stub decoder is unused
// there, but kept so the desktop binary still links a single code path.
#[cfg(not(windows))]
#[allow(dead_code)]
fn decode(_: &str, _: &SyncSender<Packet>, _: Receiver<Vec<u8>>) -> Result<f32, String> {
    Err("剧情视频需要 Windows Media Foundation".into())
}

#[cfg(windows)]
fn decode(path: &str, output: &SyncSender<Packet>, pool: Receiver<Vec<u8>>) -> Result<f32, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::{Media::MediaFoundation::*, System::Com::*};
    use windows::core::{Error, PCWSTR};

    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    struct Media;
    impl Drop for Media {
        fn drop(&mut self) {
            unsafe {
                let _ = MFShutdown();
            }
        }
    }

    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    if !path.is_file() {
        return Err(format!("视频文件不存在 {}", path.display()));
    }
    let url: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let fail = |e: Error| format!("{} — {e}", path.display());
    const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    // All COM interfaces are local to this worker. The two guards are dropped
    // after every COM object, including on errors or a disconnected channel.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(fail)?;
        let _com = Com;
        MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(fail)?;
        let _mf = Media;
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 1).map_err(fail)?;
        let attrs = attrs.ok_or("无法创建视频属性")?;
        attrs
            .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
            .map_err(fail)?;
        let reader = MFCreateSourceReaderFromURL(PCWSTR(url.as_ptr()), &attrs).map_err(fail)?;
        reader
            .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
            .map_err(fail)?;
        reader.SetStreamSelection(VIDEO, true).map_err(fail)?;
        // H.264 may pad 1080p to 1088 lines in the decoded buffer. The input
        // stream describes the display size used for the uploaded texture.
        let native = reader
            .GetNativeMediaType(VIDEO, 0)
            .and_then(|t| t.GetUINT64(&MF_MT_FRAME_SIZE))
            .map_err(fail)?;
        let media_type = MFCreateMediaType().map_err(fail)?;
        media_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(fail)?;
        media_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
            .map_err(fail)?;
        reader
            .SetCurrentMediaType(VIDEO, None, &media_type)
            .map_err(fail)?;
        let mut end = 0.0;
        loop {
            let (mut flags, mut stamp, mut sample) = (0, 0, None);
            reader
                .ReadSample(
                    VIDEO,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut stamp),
                    Some(&mut sample),
                )
                .map_err(fail)?;
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                return Err("视频解码失败".into());
            }
            if let Some(sample) = sample {
                let format = reader.GetCurrentMediaType(VIDEO).map_err(fail)?;
                let bounds = format.GetUINT64(&MF_MT_FRAME_SIZE).map_err(fail)?;
                let (cols, rows) = ((bounds >> 32) as usize, (bounds as u32) as usize);
                let width = cols.min((native >> 32) as usize);
                let height = rows.min(native as u32 as usize);
                if width == 0 || height == 0 || cols > 8192 || rows > 8192 {
                    return Err("视频分辨率不受支持".into());
                }
                let stride = format
                    .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                    .unwrap_or((cols * 4) as u32) as i32;
                let pitch = stride.unsigned_abs() as usize;
                let mut rgba = pool.try_recv().unwrap_or_default();
                rgba.resize(width * height * 4, 0);
                let buffer = sample.ConvertToContiguousBuffer().map_err(fail)?;
                let (mut ptr, mut size) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut ptr, None, Some(&mut size)).map_err(fail)?;
                // RGB32 is BGRX in memory. Only read full rows inside the locked
                // region. A negative stride means the last row comes first.
                if ptr.is_null() || pitch < width * 4 || size as usize / pitch < rows {
                    let _ = buffer.Unlock();
                    return Err("视频帧长度无效".into());
                }
                let raw = std::slice::from_raw_parts(ptr, pitch * rows);
                for (y, row) in rgba.chunks_exact_mut(width * 4).enumerate() {
                    let offset = if stride < 0 { rows - 1 - y } else { y } * pitch;
                    let input = &raw[offset..offset + row.len()];
                    for (src, dst) in input.chunks_exact(4).zip(row.chunks_exact_mut(4)) {
                        dst.copy_from_slice(&[src[2], src[1], src[0], 255]);
                    }
                }
                buffer.Unlock().map_err(fail)?;
                let duration = sample.GetSampleDuration().unwrap_or(333_333);
                end = (stamp + duration) as f32 * 1e-7;
                let frame = Frame {
                    at: stamp as f32 * 1e-7,
                    width: width as u16,
                    height: height as u16,
                    rgba,
                };
                if output.send(Packet::Frame(frame)).is_err() {
                    break;
                }
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        Ok(end)
    }
}

#[cfg(all(test,windows))]
#[test]
#[ignore="Decode every frame of the local event videos"]
fn event_movies() {
    for name in ["Iga_Loop","Iga_Main","Rrharil_Unlock","Spas_Unlock","TimeReverse_Video"] {
        let path=format!("assets/video/{name}.mp4");
        let (output,frames)=sync_channel(2);
        let (recycle,pool)=sync_channel(4);
        let handle=std::thread::spawn(move|| decode(&path,&output,pool));
        let mut prev=-1.;
        let mut count=0;
        let mut visible=false;
        for packet in frames {
            let Packet::Frame(frame)=packet else { panic!("unexpected packet"); };
            assert!(frame.at>=prev,"{name} unordered samples");
            prev=frame.at;
            assert_eq!(frame.rgba.len(), frame.width as usize * frame.height as usize * 4);
            visible |= frame.rgba.iter().step_by(4*499).any(|n| *n>60);
            count+=1;
            let _=recycle.try_send(frame.rgba);
        }
        let duration=handle.join().unwrap().unwrap();
        assert!(count>1 && duration>=prev && visible,"{name}: {count} frames at {duration}");
        println!("{name}  {count} frames  {duration:.3} s");
    }
}
