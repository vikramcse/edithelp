# Edithelp

A simple video editor for Reels, TikTok, Shorts and YouTube, for macOS and Windows. Written in Rust with [Rune](https://github.com/anomalyco/rune).

## Run it

It needs FFmpeg: `brew install ffmpeg` on a Mac, `winget install ffmpeg` on Windows. `ffmpeg` and `ffprobe` can also sit beside the program.

```sh
cargo run --release
```

## Check it

```sh
cargo test                                    # engine, interface and playback, no window needed
cargo test --test youtube -- --ignored        # a real YouTube download
cargo run -- --list-scenes                    # screens that can be drawn without a window
cargo run -- --snap out.png --scene editing --settle
cargo check --target x86_64-pc-windows-msvc   # from a Mac
cargo run --release --example speed           # time per frame
```

## Package it

`rune bundle --format app` on a Mac, `rune bundle --format win-zip` on Windows. `rune` comes from the `rune-cli` crate in the Rune repository, at the revision in `Cargo.toml`.

## Where things are

| File | What it does |
|---|---|
| `src/project.rs` | The video as a list of instructions, undo, saving |
| `src/app.rs` | Everything a person can do, with no drawing |
| `src/ui/` | The screens |
| `src/render/` | Turns a moment into a picture, for both the preview and the file |
| `src/audio.rs`, `src/sfx.rs` | Mixing, finding pauses, built-in sounds |
| `src/online.rs` | Sound search |
| `src/youtube.rs` | Clips and sounds from YouTube, through [yt-dlp](https://github.com/yt-dlp/yt-dlp) |
| `src/media.rs`, `src/export.rs` | FFmpeg: reading, writing |
| `src/preview.rs` | Playback |

Sound credits are in `assets/sounds/CREDITS.md`. Font licences are in `assets/fonts/`.
