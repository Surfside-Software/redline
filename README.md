# Redline

**Talk your agent through a drawing.** Mark up a PDF or SVG while you explain the changes. Redline puts the original plan, your marks and a narrated replay in one ZIP. It runs locally on Windows and Linux.

[**Install for Windows x64**](https://github.com/Surfside-Software/redline/releases/latest/download/Redline-Setup.exe) · [**Download for Linux x64**](https://github.com/Surfside-Software/redline/releases/latest/download/Redline-Linux-x64.zip) · [Release notes and checksums](https://github.com/Surfside-Software/redline/releases/latest)

[![Redline demo. The reviewer circles the wrong outlet, undoes it, then marks the outlet left of the sink and requests a six-inch move.](docs/demo.webp)](https://github.com/Surfside-Software/redline/releases/download/v0.2.0/Redline.mp4)

[Full demo with sound (MP4, 1 min 35 sec)](https://github.com/Surfside-Software/redline/releases/download/v0.2.0/Redline.mp4) · [Captions](https://github.com/Surfside-Software/redline/releases/download/v0.2.0/Redline.srt)

The v0.2 demo uses AI-generated voices and illustrates an agent reading the review. Redline records the instructions. You choose which agent gets the ZIP and what it can edit.

## Review your first plan

1. On **Windows**, run `Redline-Setup.exe` once, then open **Redline** from the Start menu. The installer is unsigned. On **Linux**, extract the ZIP and run `chmod +x redline && ./redline` or install the desktop launcher with `sh packaging/install-linux.sh`.
2. Choose **Open plan** or drop a PDF or SVG onto the window. Press **N** for MLeader. Drag from the feature you want changed to a clear spot for the text. Type the correction and press **Enter**.
3. Choose **Prompt** to export a review and copy instructions containing the saved ZIP path. Paste them into your agent. **Export** or **Ctrl S** saves the ZIP without changing the clipboard.
4. For a narrated review, press **Ctrl R**, wait for the timer, talk through another change and choose **Finish**.

The **Windows installer** puts Redline, FFmpeg and the supporting files in `%LOCALAPPDATA%\Programs\Redline` for your account. No administrator access is required. Once Redline opens from Start, you can delete the installer and any old portable copy. Keep any plans or exports you saved in that folder. Re-run Setup to repair the installation or use **Settings → Apps → Installed apps** to uninstall.

If you prefer the [portable Windows ZIP](https://github.com/Surfside-Software/redline/releases/latest/download/Redline-Windows-x64.zip), extract the entire folder and keep `ffmpeg.exe` beside `redline.exe`. The bundled FFmpeg is limited to Redline’s recording formats. Its license is in `assets/notices/ffmpeg` and its source and build script are in `Redline-Encoder-Source.tar.gz` on the same release.

Linux uses Wayland or X11, the XDG FileChooser portal for the picker, and PipeWire with PulseAudio compatibility or ALSA for recording. For narration on Linux or a build from source, install FFmpeg with libx264 and AAC on PATH or beside Redline. Silent reviews work without it.

![An MLeader points to the requested floor outlet on A-101](docs/review.png)

## Automatic updates

Keep opening Redline from the Start menu, desktop shortcut or portable folder. Update-enabled Windows and Linux x64 builds check GitHub Releases in the background while Redline is open. After a successful check, Redline waits 24 hours before checking again. The next launch uses the newest verified download. Redline never restarts an open review, and no service runs after you close it. The update request sends no plan names, drawings, audio or review data.

Redline keeps the installed or portable copy as a fallback. Redline stores versions under `Redline/updates` in your local application data folder. If a new version fails verification or exits before drawing its first frame, Redline tries the previous working version. Windows updates include their own FFmpeg. On Linux, put FFmpeg on PATH so every version can find it.

Versions through 0.4.1 need one manual upgrade to an update-enabled download. Builds from source skip updates unless built with a release public key. See [signing updates](packaging/updates.md) for release instructions.

## Navigate and mark up a plan

Use **Open** or drop a PDF or SVG onto the window. Reopening the same file restores your local marks, last sheet and view on each page. Redline identifies a revision by its contents, so a changed file starts clean even under the same name.

Plans open in **continuous view**. Scroll through the stack and draw on any visible sheet. Hold **Ctrl** and turn the wheel to zoom at the pointer, even while panning. For single-sheet view, press **J** or click the stacked sheets beside the zoom controls. The wheel then zooms without Ctrl.

| Action | Shortcut |
| --- | --- |
| Change sheets | Click a thumbnail or use Page Up and Page Down |
| Find a sheet by number, label or title | **Ctrl G**, then arrow keys and Enter |
| Toggle the sheet browser | **B** |
| Return to the last sheet | **Q** switches between the two most recent sheets |
| Match zoom and position on another sheet | Hold **Shift** while changing sheets |
| Back or forward through views | **Alt Left** or **Alt Right** |
| Fit the sheet | **F** or double-click the middle mouse button |
| Pan with any tool selected | Drag with the middle or right mouse button |
| Pan with the left button | **H** or hold **Space** while not recording |
| Inspect the plan beneath the marks | Hold **I** |
| Move or resize a mark | Press **V**, drag the stroke to move it, or select it and drag a corner or arrow endpoint |
| Duplicate or delete | **Ctrl** drag a mark to copy it, or press **Delete** to remove the selected mark |
| Draw | **P** pen, **M** highlighter, **A** arrow, **R** rectangle, **O** ellipse, **C** revision cloud |
| Snap lines and arrows to 45° increments, draw squares and circles | Hold **Shift** while drawing |
| Create an MLeader | Press **N** and drag from target to text, or click for an automatic landing |
| Add arrows to the same callout | After saving the text, **Shift** click each additional target with MLeader active |
| Edit a callout or attach a note to a mark | Press **N** and click the existing mark |
| Save a note or insert a line break | Enter or Shift Enter |
| Point temporarily or erase | **L** pointer, **E** eraser, **Alt** drag to erase with any tool selected |
| Undo or redo on this sheet | **Ctrl Z** or **Ctrl Shift Z** |
| Show all shortcuts | **?** |

Each drawing tool remembers its toolbar color and width during the session. Hover over a mark to preview its note. One undo restores an entire eraser drag or a cleared sheet. Zoom in to draw tighter scallops around small details. In **Marks**, jump to a mark, edit its note or delete it. Clear the text to remove a note attached to a shape. Delete an MLeader to remove its text and arrows together. Old numbered pins reopen as MLeaders with their original targets and text.

For example, zoom into the kitchen on the floor plan and **Shift** click the electrical sheet to check the same area. Matching uses relative sheet coordinates and works best when the drawings share a layout.

Search reads PDF outline titles and sheet labels. For TSDraft plots without descriptive bookmarks, Redline can also read the printed sheet IDs and titles in the standard ARCH D and example plan-set title blocks.

## Record and hand off

1. For a silent review, choose **Export** or **Ctrl S**. For narration, choose **Record** or **Ctrl R**, wait for the timer, and check the microphone meter.
2. Navigate and annotate while speaking. Space pauses or resumes the audio clock. Changes made while paused land at the same timestamp. The recording shows the drawing viewport and pointer. Desktop notifications, other apps, the toolbars and note editor stay outside it.
3. Choose **Finish**. Redline reconstructs the video and creates a ZIP in your Documents/Redline folder, falling back to your home directory. Choose another folder in Review settings or launch with `--output DIRECTORY`.
4. Play the recording from the result window. Choose **Copy agent prompt** and paste it into an agent that can read the ZIP, such as one running in T3 Code. On a different machine, transfer the ZIP and point the agent at its new location.

Every package contains the **entire source**, including sheets you did not visit. The recording includes microphone audio. Check your sharing permissions. A new recording replaces the current take for future exports. Existing ZIPs are never overwritten. You can make corrections and export again with the same video during the session, or turn the recording off in settings. After reopening a plan, the previous video remains in its exported package.

| File | Purpose |
| --- | --- |
| `START-HERE.md` | Start here for the sheet index, mark IDs, notes, positions and recording times |
| `source.pdf` or `sheet.svg` | Exact original bytes, identified by SHA-256 |
| `marked.pdf` | A separate PDF with printable vector annotations and comments when there are marks |
| `review.json` | Final marks in sheet coordinates, dimensions, labels and transforms to PDF user space |
| `review.mp4` | Narrated reviews only. H.264 at 24 fps with AAC audio |
| `timeline.json` | Narrated reviews only. Initial state and time-ordered sheet, camera, pointer and ink events |

The original PDF stays intact. View `marked.pdf` with annotations enabled. If the writer cannot annotate a PDF, Redline includes marked sheet PNGs under `previews/` and explains the fallback. SVG reviews include a marked PNG. An unlocked copy is required for password-protected plans. Use the supplied coordinates to identify CAD objects in the project.

## Build from source

Redline uses Rust and [Rune](https://github.com/anomalyco/rune). Install stable Rust, a native toolchain (MSVC with the Windows SDK on Windows), Git, CMake and curl. Linux also needs development tools, common fonts and a working graphics driver. The first build downloads and verifies PDFium 8066 and embeds the library. PDF rendering works offline after the build.

```sh
cargo build --release --locked
cargo run --release --locked
cargo run --release --locked -- "path/to/plan set.pdf" --page 3
cargo run --release --locked -- --output reviews "path/to/plan set.pdf"
```

## Verify

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -- --include-ignored
cargo run --locked -- --snap target/redline.png
```

The narrated test drives Rune with a fake input and checks streams with FFprobe. Set `REDLINE_TEST_WAV` to use a mono WAV in place of the tone. Plain `cargo test --locked` skips the external encoder tests. See [research and format notes](RESEARCH.md) for coordinate conventions, test coverage and limitations.

## License

[MIT](LICENSE) © 2026 Stephen Frederick. The demo materials, fonts and libraries retain their [third-party notices](assets/notices).
