//! Try smoothing on a file: `cargo run --release --example smooth -- clip.mp4 out-folder from to speed`.
use edithelp::{app::smooth_jobs, media, project::*, smooth};
use std::{path::PathBuf, sync::atomic::AtomicBool, time::Instant};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize, or: f64| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(or);
    let path = PathBuf::from(&a[0]);
    let i = media::probe(&path).expect("a video");
    let mut p = Project::new("t", Shape::Tall);
    p.clips.push(Clip { id: 1, path, media: i.media.expect("a picture"), width: i.width, height: i.height, hdr: i.hdr, source_len: i.len, from: n(2, 0.0), to: n(3, 4.0).min(i.len), speed: n(4, 1.0), smooth: Some(Smooth::default()), ..Default::default() });
    let (_, job) = smooth_jobs(&p).next().expect("a video");
    let t = Instant::now();
    let s = smooth::prepare(&job, a[1].as_ref(), &AtomicBool::new(false), |_| {}).expect("smooth");
    println!("{:.1} s took {:.1} s at {}x{}: {}", s.to - s.from, t.elapsed().as_secs_f64(), job.w, job.h, s.path.display());
}
