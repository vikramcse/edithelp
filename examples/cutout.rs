//! Try background removal on a file: `cargo run --release --example cutout -- clip.mp4 out-folder`.
//! Writes a few finished pictures and says how long it took.
use edithelp::{cutout, media, project::*, render::Renderer};
use std::{path::PathBuf, sync::atomic::AtomicBool, time::Instant};

fn main() {
    let a: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    let i = media::probe(&a[0]).expect("a video");
    let len = i.len.min(6.0);
    let job = cutout::Job { path: a[0].clone(), media: i.media.expect("a picture"), hdr: i.hdr, width: i.width, height: i.height, turn: 0, source_len: i.len, from: 0.0, to: len };
    let t = Instant::now();
    let m = cutout::prepare(&job, &a[1], &AtomicBool::new(false), |_| {}).expect("cutout");
    println!("{:.1} s of video took {:.1} s", m.to - m.from, t.elapsed().as_secs_f64());
    let mut p = Project::new("t", Shape::Tall);
    p.clips.push(Clip { id: 1, path: a[0].clone(), media: job.media, width: i.width, height: i.height, source_len: i.len, to: len, cut: Some(m), ..Default::default() });
    let (w, h) = Renderer::preview_size(p.shape, 960.0);
    for (n, b) in [Behind::Colour([66, 133, 244]), Behind::Blur].into_iter().enumerate() {
        p.clips[0].behind = b;
        let mut r = Renderer::new(w, h);
        for k in 0..3 {
            let f = r.frame(&p, len * (f64::from(k) + 0.4) / 3.0);
            let mut o = format!("P6\n{} {}\n255\n", f.w, f.h).into_bytes();
            o.extend(f.data.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]));
            std::fs::write(a[1].join(format!("{n}{k}.ppm")), o).unwrap();
        }
    }
}
