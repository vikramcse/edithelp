# Edithelp

A simple video editor for Reels, TikTok, Shorts and YouTube, for macOS and Windows. Written in Rust with [Rune](https://github.com/anomalyco/rune).

## Download it

Get the newest version from [the releases page](https://github.com/vikramcse/edithelp/releases/latest). After that it updates itself.

- **Mac** (Apple Silicon, macOS 13.4 or newer): the `.dmg` file. Open it and drag Edithelp into Applications. If macOS won't open it, go to System Settings, Privacy & Security, Open Anyway.
- **Windows** (64-bit): the file ending in `setup.exe`. If Windows warns about it, choose More info, Run anyway.

## Run it from the code

The finished app brings its own FFmpeg. To run it from here, install FFmpeg first: `brew install ffmpeg` on a Mac, `winget install ffmpeg` on Windows.

```sh
cargo run --release
```

## Check it

```sh
scripts/test.sh                               # every test, no window needed
scripts/shots.sh pictures home editing        # pictures of screens, side by side
scripts/try-update.sh                         # really installs, updates and closes a test copy
cargo test --test youtube -- --ignored        # a real YouTube download
cargo run -- --list-scenes                    # screens that can be drawn without a window
cargo run -- --snap out.png --scene editing --settle
cargo check --target x86_64-pc-windows-msvc   # from a Mac
cargo run --release --example speed           # time per frame
cargo run --release --example cutout -- clip.mp4 folder   # try background removal on a file
```

## Package it

```sh
scripts/ffmpeg.sh mac          # or windows; once
rune bundle --format app       # or win-setup on Windows
```

`rune` comes from the `rune-cli` crate in the Rune repository, at the revision in `Cargo.toml`. `rune-update-sign` comes from `rune-update` there, with the feature `manifest-sign`.

## Send out a new version

The app looks for new versions in this repository's releases, downloads them quietly, and shows "Restart to update".

1. Raise `version` in `Cargo.toml`, commit and push.
2. Build it for Windows: on GitHub, Actions, build, Run workflow (or `gh workflow run build`). It never starts by itself. Wait for it to finish.
3. `scripts/release.sh "What is new"`

Releases are signed with the key in `~/.edithelp-release/signing-key`. Keep a copy somewhere safe and never share it: without it, installed apps refuse every new version.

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
| `src/record.rs` | Recording a voice |
| `src/cutout.rs` | Finding people, to remove what is behind them |
| `src/update.rs` | New versions |

The model that finds people is credited in `assets/models/CREDITS.md`. Sound credits are in `assets/sounds/CREDITS.md`. Font licences are in `assets/fonts/`.
