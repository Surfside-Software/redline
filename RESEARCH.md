# Review format and validation

## Why a viewport recording

Redline follows a reviewer through the source drawing. It stores the original bytes, initial scene and timestamped changes on the microphone clock. On Finish it replays the changes into FFmpeg using the same drawing paths as the UI. A recording preserves the aspect ratio at the start of the take, even during window resizes. The long and short edges are bounded by a 1920 × 1440 frame. The PDF renderer requests the visible region at the output resolution. Stationary frames reuse the rasterized page.

There is no desktop or external-window capture. The microphone is the system default. Redline does not transcribe speech or send a ZIP to any service.

## Reading a package

Schema 2 in `review.json` separates final marks from the video timeline. Treat the final layers as the reviewer's retained marks. The recording may include retractions and an export may contain later edits. Coordinates refer to the top-left corner of the displayed page, positive right and down. Pages start at 1. Labels may repeat, so identify a page by number and source digest.

- **PDF** — points on the displayed cropped, rotated page. For `to_pdf = [a,b,c,d,e,f]`, PDF user coordinates are `[a*x+c*y+e, b*x+d*y+f]`. This uses PDFium's inverse display mapping. It does not infer the drawing's model scale.
- **SVG** — CSS pixels at the intrinsic rendered size. Preserve the SVG viewBox, aspect ratio and nested transform chain when mapping back to drawing coordinates. TSDraft entity and viewport metadata can help disambiguate targets.
- **Geometry** — a pen or highlighter uses a polyline. An arrow runs from tail to tip. A box, oval or cloud uses opposite corners. An `mleader` stores its first target, the shared elbow, then any additional targets in `points`. The `note` field contains the full text. PDF appearances and video use the same Liberation Sans Bold contours as the canvas. Older one-point note pins gain a default elbow on draft load. Stroke widths use the same units as the points. A revision cloud records its drawing zoom in `cloud_zoom`. Live views and recording replay add smaller scallops when you zoom in further. The marked PDF keeps the original spacing at the saved corners. Older drafts use the last saved zoom for that sheet.
- **Replay** — use `timeline.json` in array order, including equal timestamps. Each event carries its own page. A view contains a center and zoom. For viewport size `[w,h]` and displayed sheet size `[W,H]`, the scale is `min(w/W,h/H) * zoom`. Project a sheet point as `[w/2,h/2] + (point-center)*scale`. In continuous view, project each adjacent sheet at its own fit scale times the same zoom. Align the horizontal centers and separate the sheets by 2.5% of the viewport height. The active sheet supplies the pointer coordinate system. A `replace` event commits a moved or resized mark by ID on release. The temporary pointer, selection handles and note previews are absent from final marks.

The original file is the authoritative copy. A derived annotated PDF can invalidate existing signatures. An unlocked PDF is needed to review password-protected plans. External SVG images are ignored. SVG font substitutions may change label spacing.

## Evidence

A native Linux test ran Redline in an isolated Sway session. A virtual pointer zoomed, drew a revision cloud around the A-101 kitchen island, jumped to A-102 and pointed an arrow at the Bath 2 tub. A private PipeWire virtual microphone supplied synthesized speech. Both audio and video in the exported ZIP ran 17.333 seconds. The original PDF matched the input byte-for-byte. The marked PDF passed `qpdf --check`. Video Understanding returned both visible targets and the spoken instructions, including the request to leave the owner's bathroom unchanged. The reviewer knew the fixture in advance. This verifies delivery. A blind trial would help measure agent accuracy.

A second run used the installed Linux launcher. After recording, the reviewer attached written notes to both marks and exported again. The notes appeared in the index and in the PDF comments. Mapping the retained marks through the example’s 1:48 viewport put the entire 108 × 42 inch island inside the cloud and the arrow tip inside the Bath 2 tub. The test used the known viewport from the source drawing. Redline does not infer the model transform.

A longer Linux recording included 12 marks on seven sheets, a pause and changes between 100% and 200% display scaling. The H.264 stream, AAC stream and event timeline were each 105.750 seconds. Separate trials covered a 151-page set, two image-only sheets at 7200 × 4800 pixels, and replacing a file with a different revision under the same path.

Earlier SVG trials used the studio sample and the generated electrical sheet. The recording circled the left of two neighboring fans on E-101. Only the requested fan center fell within the stored stroke after applying the TSDraft SVG viewport transform.

Tests exercise simultaneous PDF loading, pointer-anchored zoom, sheet search, note editing, per-sheet history, failed and restored drafts, invalid input, cropped and rotated sheets, existing PDF comments, microphone denial and disconnection, export retries, recording across sheets, replay equivalence, codecs and timing. PDFium uses shared native caches. Redline serializes access to the library, including document destruction.

Physical microphones, mixed-DPI monitor changes on Windows and a blind review of an unfamiliar production drawing still need field testing.

## Storage and recovery

Local drafts live in the platform local data directory under `Redline/drafts/<sha256>.json`. The hash identifies the bytes the user actually reviewed. Drafts contain page views and marks. They do not restore undo history or recordings. The selected output directory is stored separately. Snapshots and scripted runs ignore drafts.

A take uses a private folder in the system temporary directory. On Finish, the source, timeline and microphone track are kept there until the ZIP is safely written. After success, only the video stays there for playback and re-export during the session. Closing the app or replacing a completed take cleans up its temporary directory. An encoder or output folder failure keeps the take at the path shown in the error. Export retries. Save those files elsewhere before clearing system temporary files. A crash during a live take can lose its unfinished audio or timeline.

## Provenance

The 15-sheet Calloway Residence test fixture comes from the fictional plan set in TSDraft revision `0c42d397`, rendered through its SVG and PDF plot pipeline. TSDraft supplies page labels and bookmarks with the same sheet IDs. The sample adds descriptive outline titles from the set’s sheet list. For plots with producer tsdraft and no descriptive bookmarks, Redline checks the printed captions of the two supported 36 × 24 inch title blocks before reading the title and number. It uses embedded text, so scans and other layouts fall back to page numbers when the PDF has no labels. The test drawings are excluded from the desktop downloads. TSDraft, the embedded Liberation font, Rune and the PDFium distribution notices are in [assets/notices](assets/notices). The Rune dependency and Cargo patches are pinned together. The bundled PDFium wrapper checks the upstream archive and library SHA-256 digests at build time and the library digest before loading.
