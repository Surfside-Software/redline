# Redline

Review PDF plans in a native [Rune](https://github.com/anomalyco/rune) window on Windows or Linux. Mark up sheets, talk through changes, and give an agent **one review ZIP**. Everything stays on your computer until you share it.

![Recording a kitchen island revision on the fictional Calloway Residence plan set](docs/review.png)

## Open a plan

Launch Redline for a 15-sheet sample. **Open** or drop a PDF or SVG onto the window. On a new plan, Redline starts on the first page. The sample starts on A-101. Reopening identical file contents restores local marks, the last sheet and the view for each page. A new revision starts clean even if the filename is unchanged.

- Click a thumbnail, use Page Up and Page Down, or press **Ctrl G** to search page numbers, sheet labels and PDF outline titles. Use the arrow keys and Enter to jump. Redline also reads printed sheet IDs and titles from the standard TSDraft ARCH D and example plan-set title blocks when the PDF has no descriptive bookmarks. Press **B** to hide or show it.
- Scroll to zoom at the pointer. Right-drag pans with any tool. **F** fits the sheet. 100% means the whole page fits the viewport.
- Draw with **P** for pen, **M** for highlighter, **A** for arrow, **R** for rectangle, **O** for ellipse or **C** for revision cloud. Select a color and width in the toolbar. Zoom in for tighter cloud scallops around a small detail. The PDF keeps the spacing you drew.
- Press **N** and click blank space for a numbered pin, or click a stroke to attach a note directly to that mark. Enter submits and Shift Enter adds a line. In **Marks**, locate any mark, add or edit its note, or delete the mark. Clear the text on a shape to remove just its note.
- Press **H** to pan, **L** for a temporary pointer and **E** to erase. **Ctrl Z** and **Ctrl Shift Z** undo and redo on the current sheet. Press **?** for shortcuts.

## Record and hand off

1. For a silent review, choose **Export review** or **Ctrl S**. For narration, choose **Record** or **Ctrl R**, wait for the timer, and check the microphone meter.
2. Navigate and annotate while speaking. Space pauses or resumes the audio clock. Changes made while paused land at the same timestamp. The recording shows the drawing viewport and pointer. Desktop notifications, other apps, the toolbars and note editor stay outside it.
3. Choose **Finish**. Redline reconstructs the video and creates a ZIP in your Documents/Redline folder, falling back to your home directory. Choose another folder in Review settings or launch with `--output DIRECTORY`.
4. Play the recording from the result window. Use **Copy agent prompt** in T3 Code when the agent has access to the same path. On a different machine, transfer the ZIP and point the agent at its new location.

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

## Install or build

The private **Native checks** workflow runs tests and renders the app on Windows and Linux. Run the workflow with **Build optimized desktop downloads** to get a portable artifact for each platform. Extract the ZIP first.

- **Windows x64** — run `redline.exe`. The development build is unsigned.
- **Linux x64** — run `chmod +x redline && ./redline`, or `sh packaging/install-linux.sh` to install the app and launcher for your account. Use Wayland or X11, the XDG FileChooser portal for the picker, and PipeWire with PulseAudio compatibility or ALSA for recording.
- **Recording only** — install FFmpeg with libx264 and AAC on PATH, or put its executable beside Redline. On Windows, `winget install Gyan.FFmpeg` is one option. PDF viewing, drawing and silent packages work without it.

To build from source, install stable Rust, a native toolchain (MSVC with the Windows SDK on Windows), Git, CMake and curl. Linux also needs development tools, common fonts and a working graphics driver. The first build downloads and verifies PDFium 8066 and embeds the library. PDF rendering works offline after the build.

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
