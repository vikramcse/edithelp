# Edithelp

A simple video editor for Reels, TikTok, Shorts and YouTube, on Mac and Windows. Made for people who have never edited a video: plain words, one obvious next step, and nothing can be lost.

**[Download for Mac](https://github.com/vikramcse/edithelp/releases/latest/download/edithelp-macos-aarch64.dmg)** · **[Download for Windows](https://github.com/vikramcse/edithelp/releases/latest/download/edithelp-windows-x86_64-setup.exe)**

![Editing a cake video: one-click moments on the left, the video in the middle, and the clips, words and sounds below](docs/screenshots/editing.jpg)

## What it does

**Edit**
- Add videos and photos, then cut, trim, reorder, copy and freeze them. Undo as often as you like; everything saves by itself.
- Tall, wide and square videos. Change the shape at any time.
- Remove the pauses where nobody talks, in one click.
- Change the speed, turn, flip, or put a photo or video on top.

**Make it fun**
- 15 one-click moments, such as "Wait, what?" and "Big laugh", that add the sound, the movement and the words together.
- 32 effects, 25 colour looks, 11 movements and 19 ways to join two clips, shown on your own video.
- Make a shaky clip smooth, and slow motion flow, with one switch.
- 18 text styles in any of 9 colours, with 13 animations, emoji stickers, and captions from words you type.

**Sound**
- Record your voice while the video plays.
- 46 built-in sounds and tunes, and a search for more online.
- Music gets quieter by itself when somebody talks.
- Mute one clip, or all of them at once, and keep only the music and sounds you added.

**Backgrounds**
- Remove what is behind a person without a green screen, and put a blur, a colour or a photo there. It runs on your computer; nothing is uploaded.
- Green screen clips work too.

**Finish**
- Bring in a clip, or only its sound, from a YouTube link. Watch the video in the app and drag the ends of the part you want. Use videos you have permission to use.
- Save a clip or a sound as a favourite, and use it again in your next video.
- Save in best quality or as a small file for WhatsApp, with the credits written for you.
- New versions download by themselves. Press "Restart to update" when it suits you.

**Let an AI edit for you**
- Claude and other AI apps can edit your videos through the app. See [Use it with an AI app](#use-it-with-an-ai-app).

## Screenshots

| | |
|---|---|
| ![The first screen, with three shapes to pick from](docs/screenshots/start.jpg) **Pick a shape and start** | ![Colour looks shown on the video itself](docs/screenshots/looks.jpg) **See each look on your own video** |
| ![Text styles and animations](docs/screenshots/words.jpg) **Add words that move** | ![Built-in sounds and the record button](docs/screenshots/sounds.jpg) **Add sounds or record your voice** |

## Install it

- **Mac** (Apple Silicon, macOS 13.4 or newer): open the `.dmg` file and drag Edithelp into Applications. The first time, macOS will block it: go to System Settings, Privacy & Security, Open Anyway.
- **Windows** (64-bit): open the `setup.exe` file. If Windows warns about it, choose More info, Run anyway.

These warnings appear because the app isn't signed with a paid certificate. All versions are on [the releases page](https://github.com/vikramcse/edithelp/releases).

## Use it with an AI app

Edithelp comes with an [MCP](https://modelcontextprotocol.io) server, so Claude, or any other AI app that supports MCP on your computer, can edit videos with it. Then you can ask for things like:

> Make a Reel from the clips in my Downloads called "beach". Cut the pauses, add a title and some happy music, and save it to my Desktop.

It needs Edithelp 0.2.0 or newer, installed as above and opened once. Then add it to your AI app:

- **Claude Desktop:** [three steps](docs/mcp.md#claude-desktop)
- **Cursor:** [add on a Mac](https://cursor.com/install-mcp?name=edithelp&config=eyJjb21tYW5kIjoiL0FwcGxpY2F0aW9ucy9FZGl0aGVscC5hcHAvQ29udGVudHMvTWFjT1MvZWRpdGhlbHAiLCJhcmdzIjpbIm1jcCJdfQ%3D%3D) or [on Windows](https://cursor.com/install-mcp?name=edithelp&config=eyJjb21tYW5kIjoiJHtlbnY6TE9DQUxBUFBEQVRBfVxcUHJvZ3JhbXNcXEVkaXRoZWxwXFxlZGl0aGVscC5leGUiLCJhcmdzIjpbIm1jcCJdfQ%3D%3D)
- **VS Code:** [add on a Mac](https://vscode.dev/redirect/mcp/install?name=edithelp&config=%7B%22command%22%3A%22%2FApplications%2FEdithelp.app%2FContents%2FMacOS%2Fedithelp%22%2C%22args%22%3A%5B%22mcp%22%5D%7D) or [on Windows](https://vscode.dev/redirect/mcp/install?name=edithelp&config=%7B%22command%22%3A%22%24%7Benv%3ALOCALAPPDATA%7D%5C%5CPrograms%5C%5CEdithelp%5C%5Cedithelp.exe%22%2C%22args%22%3A%5B%22mcp%22%5D%7D)
- **Claude Code**, on a Mac:

  ```sh
  claude mcp add --scope user edithelp -- /Applications/Edithelp.app/Contents/MacOS/edithelp mcp
  ```

**[The full guide](docs/mcp.md)** has the steps for these on Mac and Windows, and for ChatGPT desktop, Codex, Gemini CLI and other apps. It also has things to ask for, and what to do if it doesn't work.

Good to know:

- If the video is open in Edithelp, you see each change appear, and Undo takes it back.
- If you and the AI change the same video at the same moment, both changes are kept.
- Your original files are never changed. The only files it can replace are finished videos it saved itself.
- The AI can look for videos, photos and sounds on your computer, and the pictures it looks at are sent to the AI app you use.
- It can see the video but not hear it. It knows when somebody talks, not what they say, so give it the words for captions.

---

# For developers

Written in Rust with [Rune](https://github.com/anomalyco/rune).

## Run it from the code

The finished app brings its own FFmpeg. To run it from here, install FFmpeg first: `brew install ffmpeg` on a Mac, `winget install ffmpeg` on Windows.

```sh
cargo run --release
```

## Check it

```sh
scripts/test.sh                               # every test, no window needed
scripts/shots.sh pictures home editing        # pictures of screens, side by side
npx @modelcontextprotocol/inspector target/debug/edithelp mcp   # try the AI tools by hand
scripts/try-update.sh                         # really installs, updates and closes a test copy
cargo test --test youtube -- --ignored        # a real YouTube download
cargo run -- --list-scenes                    # screens that can be drawn without a window
cargo run -- --snap out.png --scene editing --settle
cargo check --target x86_64-pc-windows-msvc   # from a Mac
cargo run --release --example speed           # time per frame
cargo run --release --example cutout -- clip.mp4 folder   # try background removal on a file
cargo run --release --example smooth -- clip.mp4 folder 0 4 1   # try smoothing: from, to, speed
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
| `src/mcp/` | Editing by AI apps: the conversation, and the tools. The guide for people is `docs/mcp.md` |
| `src/cutout.rs` | Finding people, to remove what is behind them |
| `src/smooth.rs` | Taking out shaky hands, and slow motion that flows |
| `src/favourites.rs` | Clips and sounds kept for other videos |
| `src/picker.rs`, `src/ui/picker.rs` | Watching a YouTube video and choosing a part of it |
| `src/update.rs` | New versions |

The model that finds people is credited in `assets/models/CREDITS.md`. Sound credits are in `assets/sounds/CREDITS.md`. Font licences are in `assets/fonts/`.

The screenshots show "[Cake making](https://commons.wikimedia.org/wiki/File:Cake_making.webm)" by Adimora chidinma, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), shortened and slowed down, and "[Strawberry and mango cake](https://commons.wikimedia.org/wiki/File:Strawberry_and_mango_cake.jpg)" by King Dig Dug, CC0.
