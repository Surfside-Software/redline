# Redline

Redline records a spoken review of an SVG plan. Draw on the sheet, zoom in on a detail and point while you talk. The app saves a video, the original drawing, the microphone track and the timed marks for an agent to inspect.

This is an early Rust and [Rune](https://github.com/anomalyco/rune) desktop prototype for Windows and Linux. It records its own plan viewport. Other windows, desktop notifications and the app toolbar stay out of the video.

## Try a review

Install stable Rust and FFmpeg with the libx264 and AAC encoders on PATH. For Windows use the MSVC Rust toolchain with the Visual Studio C++ build tools. On Linux install a working Wayland or X11 desktop, PipeWire with PulseAudio compatibility or ALSA, and common fonts such as Liberation Sans and Mono.

From the repository root, run the sample or supply an SVG as the first argument.

```sh
cargo run --locked
cargo run --locked -- "path/to/sheet.svg"
```

1. Click **Record + mic**. Wait for the timer and speak to check the level.
2. Drag with the left mouse button to draw. Use the right button to pan and scroll to zoom toward the cursor. **Fit sheet** resets the view. **Undo** removes the last stroke.
3. Click **Stop & save** and wait for the saved folder to appear in the status line. Video encoding runs after capture.
4. Open the MP4 to check the result. Give an agent the review folder and the matching drawing source when ready.

Each recording starts with the marks already visible on the sheet. To clear them, undo them or reopen the app. Unrecorded edits are temporary. Finish a recording before quitting. A crash can lose the event log.

## What the agent receives

Each take has its own directory under `reviews/` in the current working directory. That directory is ignored by Git. The app does not upload anything. Sharing a review with an agent may upload both voice and drawing content.

| File | Contents |
| --- | --- |
| `review.mp4` | Reconstructed viewport, pointer, red ink and narration, 1280 × 720 at 24 fps, H.264 and AAC |
| `sheet.svg` | The exact SVG bytes loaded when the app opened, including any TSDraft metadata |
| `review.json` | Initial view, existing strokes and timed pointer, stroke, undo and view events |
| `voice.wav` | Original microphone track before AAC encoding |

For a first pass, try this prompt with the folder path in T3 Code.

> Review the MP4 with audio and check each request against the original sheet and timed marks. List each requested change with its timestamp, sheet location and any ambiguity. Respect spoken corrections and undone marks. Flag uncertain targets and dimensions. Wait for my approval before editing.

The prototype has no automatic T3 integration. It works with a single SVG at a time. PDF, desktop capture, entity picking and a revision comparison are open work. See [research notes](RESEARCH.md) for the coordinate system, test evidence and next experiments.

## Verify

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -- --include-ignored
cargo run --locked -- --snap target/redline.png
```

The export test needs FFmpeg and ffprobe. It drives Rune with a fake microphone and saves its take under `target/test-reviews/`. Set `REDLINE_TEST_WAV` to a mono PCM WAV to use a spoken fixture in place of the tone. The fake input loops, so include enough silence at the end. Running plain `cargo test --locked` skips only this external-tools test.
