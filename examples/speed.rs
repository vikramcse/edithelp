//! How long each frame takes to draw. `cargo run --example speed -- video.mp4 [photo.jpg]`
use edithelp::{media, project::*, render::Renderer};
use std::time::Instant;
fn main() {
    let path: std::path::PathBuf = std::env::args().nth(1).expect("a video").into();
    let i = media::probe(&path).unwrap();
    let mut p = Project::new("speed", Shape::Tall);
    p.clips.push(Clip { id: 1, path, media: i.media.unwrap(), width: i.width, height: i.height, source_len: i.len, to: i.len, hdr: i.hdr, ..Default::default() });
    let run = |p: &Project, w: usize, h: usize| {
        let mut r = Renderer::new(w, h);
        r.frame(p, 0.0);
        let t = Instant::now();
        for n in 1..40 { r.frame(p, n as f64 / FPS); }
        t.elapsed().as_secs_f64() / 39.0 * 1000.0
    };
    println!("plain: preview {:.1} ms, export {:.1} ms", run(&p, 540, 960), run(&p, 1080, 1920));
    p.clips[0].fit = Fit::Blur; p.clips[0].look = "Cinema".into(); p.clips[0].motion = "Slow zoom in".into();
    p.words.push(Words { id: 2, text: "Hello there everybody".into(), len: 9.0, anim: "Highlight words".into(), ..Default::default() });
    println!("busy:  preview {:.1} ms, export {:.1} ms", run(&p, 540, 960), run(&p, 1080, 1920));
    for (fx, _) in edithelp::render::fx::FX.iter().skip(1) {
        let mut p = p.clone(); p.clips[0].fx = fx.to_string();
        let ms = run(&p, 540, 960);
        if ms > 16.0 { println!("  {fx}: preview {ms:.1} ms"); }
    }
}
