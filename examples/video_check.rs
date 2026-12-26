mod video {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/target/inventory/video.rs"));
    pub fn check(path:&str) {
        let v = Video::open(path);
        let start = std::time::Instant::now();
        let mut count = 0;
        let mut next = 1.5;
        loop {
            match v.frames.recv_timeout(std::time::Duration::from_secs(30)).unwrap() {
                Packet::Frame(frame) => {
                    count+=1;
                    if frame.at >= next {
                        let file = format!("target/inventory/{}_{}.png",std::path::Path::new(path).file_stem().unwrap().to_string_lossy(),next);
                        let img = ::image::RgbaImage::from_raw(frame.width as u32,frame.height as u32,frame.rgba.clone()).unwrap();
                        ::image::imageops::thumbnail(&img,480,270).save(file).unwrap();
                        next += 6.0;
                    }
                    let _=v.recycle.try_send(frame.rgba);
                }
                Packet::Finished(r) => {
                    println!("{} : {:?}, {} frames in {:?}",path,r,count,start.elapsed());
                    break;
                }
            }
        }
    }
}
fn main() {
    for arg in std::env::args().skip(1) {video::check(&arg);}
}
