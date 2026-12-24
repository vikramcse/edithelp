# Edithelp: plan

Working name, taken from the folder. Written 23 December 2026, updated the same day after the first version was built. Section 8 says what exists.

A desktop video editor for macOS and Windows, written in Rust with Rune, that a non-technical person can use to make Reels, TikToks, Shorts and YouTube videos.

## 1. Rules we design by

1. **One obvious next step.** Every screen has one main button. No panels full of icons.
2. **Words, not jargon.** "Make it pop", not "scale keyframe". "Quieter when talking", not "ducking".
3. **Show, don't name.** Effects, transitions and caption styles preview on *her* clip when she points at them.
4. **Nothing can be lost.** Autosave after every change, unlimited undo, and original videos are never modified.
5. **Good by default.** If she adds clips and presses Export, the result should already look decent.
6. **Works offline.** Only sound search, AI sounds and uploading need internet.

## 2. What the research found, and what it changes

### Rune instead of Blood

The first plan used Blood. We moved to [Rune](https://github.com/anomalyco/rune), which means the app is written in **Rust**.

| Finding | Effect on the plan |
|---|---|
| Rune supports macOS and Windows. All of our code passes the compiler's check for Windows from this Mac. | Both systems share one codebase from the start. |
| It has speaker output, file dialogs, dropped files and live pixels in a window. Blood lacked several of these. | No C layer to write. |
| It runs the whole interface without a window. | Clicks, drags and typing are covered by tests. |
| It is pre-release. | Pinned to one revision. Upgrade only on purpose. |

### How Reels and TikToks are made

Figures here come from editing-tool companies, so treat them as direction rather than fact.

- **Captions matter most.** One vendor's analysis found them in about 80% of clips, mostly animated word by word.
- **The first 1 to 2 seconds decide** whether people stay, so a text hook at the start is standard.
- **Pauses get cut out**, often with a 10 to 15% zoom on each cut to hide the jump.
- **Sound effects land on moments**: a whoosh on a cut, a boom on a reveal, a laugh on a joke.
- **Cuts land on the beat** in photo dumps, travel and outfit videos.
- Instagram's own editor, Edits, includes cut silences, auto captions, cutout, green screen, keyframes and 400+ sound effects. That is the bar to meet.

### Trending songs: a limit no editor can remove

Trending songs are licensed for use *inside* Instagram and TikTok. We can't legally put them in an exported file. Instead she can cut to the song's beat in our app, export without the song, and add it in Instagram. The app will offer this as a "Song will be added in Instagram" switch.

## 3. How she makes a video

1. **Start.** "What are you making?" Reel / TikTok / Short, YouTube video, or Square post.
2. **Add.** Drop in videos and photos, or press the big Add button. They line up in order.
3. **Tidy.** One button: "Remove pauses". She sees what will go and can keep any piece.
4. **Decorate.** Captions, text, sounds, music, effects.
5. **Check.** The app warns about text hidden under Instagram's buttons, quiet voice, or a black gap.
6. **Export.** Pick where it's going. The settings are chosen for her.

### Main screen

```text
+----------------------------------------------------------------+
|  < My videos      Beach day              Undo Redo   [ Export ] |
+---------+-----------------------------------+------------------+
| Add     |                                   |  This clip       |
| Text    |        +-----------------+        |                  |
| Captions|        |                 |        |  Speed    ---o-- |
| Sounds  |        |   her video     |        |  Volume   --o--- |
| Music   |        |                 |        |  Look     Warm > |
| Effects |        |                 |        |  Zoom     Slow > |
| Stickers|        +-----------------+        |                  |
|         |            > 0:07 / 0:31          |  [ Split ] [Bin] |
+---------+-----------------------------------+------------------+
| clips    [ beach ][ ice cream ][ dog ][ sunset ]          [+]   |
| words    [ "wait for it" ]        [ captions............... ]   |
| sounds          (whoosh)      (laugh)                           |
| music    [ ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~ ]   |
+----------------------------------------------------------------+
```

- Clips snap together. Deleting one closes the gap. There are no numbered tracks.
- The right side shows only what applies to the thing she selected.
- "More controls" reveals the detailed settings, such as keyframes, for you.

## 4. Features

**V1** is the first version she uses for real posts. **V2** follows. **Later** is wanted but not planned in detail.

### Editing

| Feature | When |
|---|---|
| Trim, split, delete, reorder, duplicate, undo and redo | V1 |
| Photos as clips, with gentle movement | V1 |
| Speed 0.25x to 4x with natural voice pitch; reverse; freeze frame | V1 |
| Crop, rotate, flip, fit or fill, blurred background for sideways videos | V1 |
| Remove pauses | V1 |
| Picture on top of video (picture-in-picture), split screen | V1 |
| Record a voiceover while watching | V1 |
| Cut to the beat | V2 |
| Speed ramps with ready-made shapes | V2 |
| Edit by deleting words from the transcript | V2 |
| Steady shaky video; keep a moving person in frame | V2 |
| Turn one long video into several Shorts | Later |
| Record screen or webcam | Later |

### Text and captions

| Feature | When |
|---|---|
| Automatic captions, made on the computer, free, nothing uploaded | Later |
| 12 caption styles, including word-by-word highlight, pop and karaoke | V1 |
| Fix a wrong word by clicking it | V1 |
| 25 animated text styles: hook, title, name tag, countdown, list, "Part 2" | V1 |
| Emoji and non-English scripts | V1 |
| Text behind the person; translated captions | V2 |

### Effects

"Every effect the big editors have" is thousands. We build these families first, then add more cheaply, because each effect is one small file and not a change to the app.

| Family | V1 | V2 |
|---|---|---|
| Movement | Punch-in, slow zoom, shake, bounce, spin, pulse; take out shaky hands, slow motion with real pictures in between | Follow a face, parallax photos, full keyframes |
| Transitions | Cut, fade, slide, whip, zoom, flash, blur, spin, glitch, film burn (about 20) | Object wipe, match cut |
| Looks | 25 colour looks, plus brightness, contrast, warmth, "Fix my colours" | Import LUT files, match two clips |
| Style | Blur, glow, VHS, film grain, glitch, old film, black and white, vignette, RGB split, mirror, light leaks (about 30) | Cartoon, neon outline, clones, motion trails |
| Cutout | Green screen; remove background without one (people only); circle, heart and rectangle shapes | Outline a person |
| Stickers | Emoji, arrows, circles, subscribe and follow, GIFs | Stick to a moving object |
| Voice | Clean up noise, louder and clearer, chipmunk, deep, robot, echo, phone | More voices |

### One-click moments

These combine picture, text and sound, and they're what makes the app feel easy:

| Button | What it does |
|---|---|
| **Wait, what?** | Freeze, zoom on the face, record scratch |
| **Dramatic** | Slow zoom, black and white, deep boom |
| **Sad** | Slow motion, grey look, sad violin |
| **Big laugh** | Punch-in, shake, laugh |
| **Before / After** | Split or swipe between two clips, with a whoosh |
| **Fail** | Freeze, red tint, sad trombone |
| **Reveal** | Drum roll, flash, sparkle |

Time cards such as "One hour later": we tried our own artwork with a computer voice, and it was removed because it didn't look or sound like the real one. The real one comes in through a YouTube link.

### Whole-video templates (V2)

Photo dump on the beat, day in my life, recipe, travel, talking to camera, product review, birthday.

## 5. Sounds

A **Sounds** button opens one search box and picture tiles. Point to hear it, click to add it at the current moment.

| Source | What she gets | Needs |
|---|---|---|
| **Built in** (V1) | About 200 checked sounds: laughs, crying, gasps, boos, whooshes, booms, record scratch, crickets, drum roll, ticking, animals, cash register. Works offline. | Nothing |
| **Online search** (V1) | Type "baby laughing" and get results from Freesound, directly or through Openverse | One free key, set up once by you |
| **Her own** (V1) | Drop in any audio file, or take the sound out of a video | Nothing |
| **Make a sound** (V2) | Type "a duck laughing in a cave" and AI creates it. Also gives narrator voices | ElevenLabs account; paid plan for commercial use |

- **Search.** Both libraries worked for this in testing or in their docs. Openverse found 240 results each for laugh, crying, whoosh, record scratch and applause, and 210 for baby crying. Without a key it allows only 10 searches a day, so we need a key.
- **Rights.** Results default to sounds that are free to use without credit. If a sound needs credit, the app writes the credit line for the post.
- **Business use.** Freesound's API is free only for non-commercial use. If the channel earns money or we sell the app, we need to ask them, or rely on the built-in sounds and ElevenLabs.
- **Meme-sound sites.** We won't search these inside the app, because the clips are often copyrighted recordings. She can still drop in a file she has.
- **Automatic help.** Music goes quieter while someone talks, and everything is balanced so no sound is painfully loud.

## 6. Export and posting

She picks a destination, not a format.

| Choice | Output |
|---|---|
| Instagram Reel, TikTok, YouTube Short | 1080 x 1920, 30 fps, H.264 and AAC in MP4 |
| YouTube video | 1920 x 1080, or 4K if the clips are 4K |
| Square or portrait post | 1080 x 1080 or 1080 x 1350 |
| All of them | One click, several files, with the framing adjusted for each |

Video length limits and exact bitrates get checked against each platform's own help pages when we build this.

| Posting | When | Why |
|---|---|---|
| **Send to my phone** with a QR code over home Wi-Fi | V1 | Best route for Instagram and TikTok, because trending songs are added there |
| Open the upload page with the file ready | V1 | No accounts or approvals needed |
| Cover picture maker, and title and hashtag notes | V1 | |
| **Upload to YouTube directly** | V2 | Since 2 November 2026, YouTube no longer forces uploads from unapproved apps to be private. They now default to *public*, so our app will always set private first |
| Upload to Instagram directly | Later | Needs a professional account and an app registered with Meta |
| Upload to TikTok directly | Later | Posts from unapproved apps reportedly stay private until TikTok audits the app |

## 7. How it's built

| Job | Choice | Why |
|---|---|---|
| Screens, playback sound, dialogs | Rune | Same code on both systems |
| Reading and writing video | FFmpeg, run as a separate program | Opens almost anything, and a bad file can't crash the app. Uses the computer's video chip when it works |
| Picture | Our own renderer on the processor | Effects are plain Rust. About 4 ms a frame for the preview and 15 ms at 1080 x 1920 on this Mac |
| Words | cosmic-text with bundled fonts | Hindi and emoji use the computer's own fonts |
| Online sounds | The `curl` that comes with macOS and Windows | No network code of our own |

**Design choices that matter**

- **One renderer.** Preview and export run the same code, so the file matches what she saw.
- **Sound is the master clock.** Picture follows sound, so they can't drift apart.
- **Edits are a list of instructions.** The project file is readable text plus links to her originals.
- **HDR phone video is converted**, so it doesn't look washed out.

## 8. What exists, and what's next

**Built:** the three shapes; add, cut, trim, reorder, copy, delete, undo; photos; speed; freeze; remove pauses; picture on top; green screen; 32 effects; 25 looks; 11 movements; 19 joins; 18 text styles in 9 colours with 13 animations; taking out shaky hands, and slow motion that flows; emoji; 15 one-click moments; 2 end cards; a clip, or only its sound, from a YouTube link; about 46 built-in sounds; online sound search; music that gets quieter under talking; captions from text she types; recording a voice over the video; removing the background behind people, on both systems, without a green screen; deleting a video to the Trash; a dark look like professional editors; updates from GitHub Releases, with FFmpeg inside the app; autosave; an MCP server, so AI apps can edit videos; export in best and small sizes with credits and links to each site.

**Next, in this order:**

1. She tries it. Anything she can't find gets moved or removed.
2. Try it on a real Windows laptop. GitHub tests it on Windows when you press Run workflow, but that computer has no microphone, camera chip or screen.
3. Send to phone with a QR code.
4. Then the V2 features in section 4: beat cuts, templates, YouTube upload.

Automatic captions are left out for now, by choice.

## 9. Risks

| Risk | Plan |
|---|---|
| Rune changes or breaks | Pinned revision, and tests that drive the real interface |
| Windows behaves differently from the Mac | Run the tests there before she depends on it |
| Long videos use a lot of memory, because all the sound is held at once (roughly 350 MB for 10 minutes) | Fine for Reels. Stream it from disk before long YouTube videos |
| Free sound search is limited without a key (Openverse allows 10 searches a day) | Add a free Freesound key in the app |
| YouTube changes and downloads stop working | The app updates its helper (yt-dlp) by itself when a download fails |
| Clips from other people's videos get muted, blocked or claimed. YouTube's terms also don't allow downloading without permission | The app says who owns a clip before it's added. Safest with her own videos and Creative Commons ones |
| Too many features make it confusing | She tests every step |
| Security warnings when installing | Fine at home. Sharing it needs an Apple developer account and a Windows signing certificate, both paid |

## 10. Decisions needed

1. **Which computer does she use?** *Assumed: Mac first.*
2. **What languages does she speak in her videos?** Affects captions and fonts. *Assumed: English plus one Indian language.*
3. **Is this just for your family, or might you sell it? Does her channel earn money?** Affects sound licences and signing. *Assumed: family use, not earning yet.*
4. **What does she make most?** Talking to camera, cooking, travel, comedy. Decides which one-click moments and templates come first. *Assumed: a mix.*

Two or three Reels she'd love to be able to make would help more than any feature list.

## Sources

- Rune: [repository](https://github.com/anomalyco/rune)
- Editing styles: [OpusClip tips](https://www.opus.pro/blog/video-editing-tips), [OpusClip first 3 seconds](https://www.opus.pro/blog/viral-tiktoks-first-3-seconds-2026), [Klap](https://klap.app/blog/social-media-video-editing), [Kapwing](https://www.kapwing.com/resources/video-editing-techniques/), [Revid](https://www.revid.ai/blog/how-to-make-cool-edits)
- Instagram Edits: [Unfollr guide](https://www.unfollr.com/blog/instagram-edits-app-guide), [comparison with CapCut](https://www.vidpal.ai/blog/instagram-edits-vs-capcut-2026)
- Sounds: [Freesound API terms](https://freesound.org/docs/api/terms_of_use.html), [Openverse API](https://api.openverse.org/v1/), [ElevenLabs sound effects terms](https://elevenlabs.io/sound-effects-terms), [Instagram music help](https://help.instagram.com/ipad-app/402084904469945)
- Posting: [YouTube API revision history](https://developers.google.com/youtube/v3/revision_history), [Instagram publishing](https://developers.facebook.com/docs/instagram-platform/content-publishing/), [TikTok audit, third party](https://www.socialync.io/blog/tiktok-content-posting-api-guide-2026)
- Export sizes: [Pictory](https://pictory.ai/blog/instagram-reel-size), [Renderforest](https://www.renderforest.com/blog/instagram-reel-specs-aspect-ratio)
- Video libraries: [FFmpeg licence](https://ffmpeg.org/legal.html), [FFmpeg encoders](https://ffmpeg.org/ffmpeg-codecs.html)
