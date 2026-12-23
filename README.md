<p align="center">
  <img src="docs/banner.webp" width="100%" alt="CleanCut. Trim, stitch and share clips in seconds.">
</p>

<p align="center">
  A small, fast clip editor for Windows.<br>
  Drop in a recording, drag its edges, and export it for YouTube and Discord at the same time.
</p>

<p align="center">
  <a href="https://github.com/Rixcy/CleanCut/releases/latest"><img src="https://img.shields.io/badge/Download-Windows_10_and_11-FFD426?style=for-the-badge&labelColor=1B1B1E" alt="Download for Windows 10 and 11"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/Licence-MIT-34343A?style=for-the-badge&labelColor=1B1B1E" alt="MIT licence"></a>
</p>

<img src="docs/demo.webp" width="100%" alt="The end of a clip is dragged to trim it. The timeline zooms in to single frames, then another clip is dropped into the cut.">

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/trim.webp" alt="Trimming the end of a clip, zoomed in, with the last frame in the preview">
      <h3>Trim to the exact frame</h3>
      <p>Drag either end of a clip and the preview shows the frame you are cutting on. Hold still and the timeline zooms in to single frames, like trimming a video on an iPhone.</p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/sound.webp" alt="A sound effect and music on their own tracks under the video, with the volume at 150%">
      <h3>Edit the sound on its own</h3>
      <p>Put music and effects under the video, or detach a clip's sound onto its own track. Trim, move, mute or turn up each one.</p>
    </td>
  </tr>
  <tr>
    <td valign="top">
      <img src="docs/export.webp" alt="The export window with YouTube and Discord ticked">
      <h3>Export every version at once</h3>
      <p>Tick the presets you want and get a file for each. Change them, make your own, and star your favourites so they are ticked every time.</p>
    </td>
    <td valign="top">
      <img src="docs/exported.webp" alt="Two finished files, 25.4 MB for YouTube and 19.6 MB for Discord">
      <h3>Stay under Discord's limit</h3>
      <p>Set a size limit and CleanCut finds the sharpest picture that fits. Then press Copy and paste the video straight into a chat.</p>
    </td>
  </tr>
</table>

- **Stitch clips together.** Drop them side by side, drag them into order and split them anywhere. The gaps close by themselves.
- **Keep a library.** Videos and sounds wait on the left until you need them, and everything is still there next time.
- **Open almost anything.** MP4, MOV, MKV, WebM, AVI, WMV, HDR videos from a phone, MP3, WAV and more.
- **Stay private.** There is no account, upload or tracking. Your videos never leave your PC.

## Install

Download the installer from the [latest release](https://github.com/Rixcy/CleanCut/releases/latest) and run it. It is about 33 MB and does not need an administrator.

> [!NOTE]
> The installer is not signed, so Windows may say that it protected your PC. Choose **More info**, then **Run anyway**.

## Shortcuts

| Keys                                        | What they do                                        |
| ------------------------------------------- | --------------------------------------------------- |
| <kbd>Space</kbd>                            | Play or pause                                       |
| <kbd>S</kbd>                                | Split at the playhead                               |
| <kbd>Delete</kbd>                           | Delete the selected clip                            |
| <kbd>M</kbd>                                | Mute the selected clip                              |
| <kbd>←</kbd> <kbd>→</kbd>                   | Move one frame, or one second with <kbd>Shift</kbd> |
| <kbd>Home</kbd> <kbd>End</kbd>              | Go to the start or the end                          |
| <kbd>Ctrl</kbd> + <kbd>C</kbd> <kbd>V</kbd> | Copy and paste a clip, or paste files from Explorer |
| <kbd>Ctrl</kbd> + <kbd>Z</kbd> <kbd>Y</kbd> | Undo and redo                                       |
| <kbd>Ctrl</kbd> + <kbd>E</kbd>              | Export                                              |
| <kbd>Ctrl</kbd> + scroll                    | Zoom in and out                                     |
| <kbd>Esc</kbd>                              | Cancel a drag                                       |

## Build it yourself

You need Windows, [Node.js](https://nodejs.org) 22.12 or newer, [Rust](https://rustup.rs) and the [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/).

```sh
git clone https://github.com/Rixcy/CleanCut.git
cd CleanCut
npm install
npm run ffmpeg       # downloads the FFmpeg tools that ship with the app
npm run tauri dev    # starts the app
npm run tauri build  # makes the installer, in src-tauri/target/release/bundle/nsis
```

CleanCut is a [Tauri](https://tauri.app) app. The interface is [Svelte](https://svelte.dev), and a small Rust core runs [FFmpeg](https://ffmpeg.org) to read and make videos.

| File                       | What it does                                    |
| -------------------------- | ----------------------------------------------- |
| `src/lib/timeline.ts`      | The timeline and every edit, as plain functions |
| `src/lib/player.svelte.ts` | Plays the timeline across clips and tracks      |
| `src-tauri/src/media.rs`   | Reads files and makes thumbnails and waveforms  |
| `src-tauri/src/export.rs`  | Turns the timeline into a video                 |

`npm test` checks the timeline. `cargo test`, run in `src-tauri`, makes real exports and checks their frames, sound and size. To release a version, push a tag such as `v1.0.0`, and GitHub builds the installer and publishes it.

## Licence

CleanCut is under the [MIT licence](LICENSE). The installer includes [FFmpeg 9.1](https://github.com/GyanD/codexffmpeg/releases/tag/9.1), which is under the GPL version 3, and its source code is [on GitHub](https://github.com/FFmpeg/FFmpeg/tree/n9.1). The clips in the pictures are from [Big Buck Bunny](https://peach.blender.org) by the Blender Foundation, under [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
