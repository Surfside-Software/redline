# First recording experiment

The first question was whether a spoken instruction, a small target on a drawing and an exact record of the pen motion can travel together from a native desktop window to an agent.

## What worked

On an Arch Linux laptop, a native Rune window opened in an isolated Sway Wayland session. A virtual pointer clicked Record, drew a loop around a receptacle on the sample sheet, zoomed in and clicked Stop. An isolated PipeWire server with a virtual microphone supplied synthesized speech through the Linux audio backend. The resulting recording contained 4.350 seconds of audio and 4.375 seconds of video. This checks the real window and recording path without using a physical microphone or recording another application.

The Video Understanding tool in an Astra session returned both the moving red mark around the left receptacle on the upper wall of room 102 and the spoken request to move it six inches to the right. The author knew the script, so this establishes media delivery only. A useful accuracy test would give a fresh session an unseen review and compare its change list against a human key, including a retracted instruction and two nearby targets.

A TSDraft outdoor kitchen SVG rendered with dimensions, notes and leaders. In an earlier render the SVG parser silently dropped text when generic font names resolved to missing families. The viewer now sets font fallbacks from installed families. A test checks for visible text inside the sample title block. Always check critical dimensions against the source because substitutions can still affect spacing.

## Test with a generated electrical sheet

A second live run used E-101 from the fictional TSDraft plan set, generated with `toSVG` and the example xrefs. The saved sheet matched the input byte for byte. The recording zoomed to 216% and circled the left of two adjacent fans. The synthesized voice asked to move that fan one foot to the right and leave the other alone. The resulting MP4 played back through the video tool with audible instructions and the correct fan circled.

A separate calculation checked the pen coordinates against the SVG. In viewport `vp-E-101-L1`, the transform maps a block center `(x, y)` to sheet point `(8.1 + x/64, 24 - (17.25 + y/64))`. Of four first-floor fan centers, only entity 10275 at `(10.6, 2.265625)` was inside the recorded stroke. Its neighbor 10276 at `(12.1625, 2.265625)` was outside. These indices belong to this particular build. This check was specific to the sample, and the app does not yet perform it automatically.

## Why keep the events

The app holds the reviewed SVG in memory and takes an initial snapshot of the view and strokes. It uses elapsed microphone time for event timestamps. On Stop it writes the event log, then replays it into FFmpeg. Recording the plan this way avoids showing the review controls in the export and keeps encoding work out of the pen input loop.

Schema 1 stores points in the SVG's intrinsic rendered width and height, in CSS pixels measured from the top left. The view maps these to the 1280 × 720 viewport as `screen = sheet * scale + offset`. Store the events in array order even when timestamps match. A view change replaces the transform. The two renderers use the same cached sheet raster, sized at twice the fitted viewport. Large zoom factors soften the sheet. The agent can reopen the original SVG for more detail.

These points need one more conversion to identify CAD entities. Account for the SVG viewBox, aspect ratio, nested transforms and individual CAD viewports. For TSDraft, carry the sheet name, drawing revision and source call table with the SVG. Look up `data-entity`, `data-id`, `data-layer` and `data-viewport` where present. Keep the range of possible targets when a mark crosses several objects. A stroke index alone cannot reliably identify an object across revisions.

## Next platform checks

- **Windows.** Verify a real microphone with the default input and a mixed-DPI two-monitor setup. For other applications, check [Windows Graphics Capture](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture) availability, bind the picker to the native window and test resizing a selected source while recording.
- **Linux.** The Hyprland desktop reported ScreenCast source flags 7 and cursor flags 3. It advertises monitor and window selection and hidden or embedded cursors. Test the [ScreenCast portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) with a user-selected source and PipeWire. Map compositor coordinates to actual frame dimensions, especially with fractional scaling. Verify the cursor appears once.
- **Overlay.** Start with Rune's [overlay lab](https://github.com/anomalyco/rune/tree/cae852d8eabd084f5cc92059277c3b0fa2ec137d/examples/overlay-lab). Verify click-through and interactive modes independently. A selected application window can omit an external overlay. A monitor capture can already contain it. Test both for missing or duplicated ink before relying on desktop mode.

Rune is pre-release. Keep its Git revision and the matching Cargo patches together. The [sketch example](https://github.com/anomalyco/rune/tree/cae852d8eabd084f5cc92059277c3b0fa2ec137d/examples/sketch) and [microphone backend](https://github.com/anomalyco/rune/tree/cae852d8eabd084f5cc92059277c3b0fa2ec137d/crates/rune-media/src/recorder) are useful starting points for input and recording changes.
