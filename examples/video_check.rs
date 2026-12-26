//! Sample the real decoder. A clean checkout has no generated Rust files.
#[cfg(windows)]
fn main() -> Result<(), String> {
    use std::{path::Path, time::Instant};
    let output = Path::new("target/inventory");
    std::fs::create_dir_all(output).map_err(|e| e.to_string())?;
    for path in std::env::args().skip(1) {
        let stem = Path::new(&path).file_stem().ok_or("Missing filename")?.to_string_lossy();
        let start = Instant::now();
        let mut count = 0;
        let mut next = 1.5;
        let duration = opphilon::video::Video::inspect_frames(&path, |at, width, height, rgba| {
            count += 1;
            if at >= next {
                let image = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(
                    width.into(), height.into(), rgba,
                ).ok_or("Invalid RGBA frame")?;
                image::imageops::thumbnail(&image, 480, 270)
                    .save(output.join(format!("{stem}_{next}.png")))
                    .map_err(|e| e.to_string())?;
                next += 6.0;
            }
            Ok(())
        })?;
        println!("{path}  {duration:.3}s  {count} frames in {:?}", start.elapsed());
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Video inspection requires Windows Media Foundation.");
}
