use crate::{plan::Plan, review::*};
use resvg::tiny_skia::*;
use std::{
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
};

const FPS: u64 = 24;

fn frame(plan: &Plan, page: &Page, output: &mut Pixmap) {
    output.fill(Color::from_rgba8(33, 43, 55, 255));
    let [x, y] = page.view.offset;
    let sx = page.view.scale * plan.size[0] / plan.image.width() as f32;
    let sy = page.view.scale * plan.size[1] / plan.image.height() as f32;
    let transform = Transform::from_row(sx, 0., 0., sy, x, y);
    let sampling = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..Default::default()
    };
    output.draw_pixmap(0, 0, plan.image.as_ref(), &sampling, transform, None);
    let mut paint = Paint::default();
    paint.set_color_rgba8(224, 45, 67, 255);
    let stroke = Stroke {
        width: 4.,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    for points in &page.strokes {
        let mut path = PathBuilder::new();
        let mut screen = points.iter().map(|&p| page.view.screen(p));
        if let Some([x, y]) = screen.next() {
            path.move_to(x, y);
            path.line_to(x, y);
            for [x, y] in screen {
                path.line_to(x, y);
            }
        }
        if let Some(path) = path.finish() {
            output.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }
    if let Some(p) = page.pointer {
        let [x, y] = page.view.screen(p);
        if let Some(dot) = PathBuilder::from_circle(x, y, 8.) {
            paint.set_color_rgba8(0, 140, 198, 210);
            output.fill_path(&dot, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
}

// Replay in timestamp order. For a stationary viewport, reuse the last frame.
fn replay(review: &Review, plan: &Plan, mut sink: impl Write) -> io::Result<()> {
    let mut page = review.initial.clone();
    let mut events = review.events.iter().peekable();
    let mut output = Pixmap::new(W, H).unwrap();
    let count = (review.duration_ms * FPS).div_ceil(1000).max(1);
    for i in 0..count {
        let ms = if i + 1 == count {
            review.duration_ms
        } else {
            i * 1000 / FPS
        };
        let mut dirty = i == 0;
        while let Some(event) = events.next_if(|e| e.ms <= ms) {
            page.apply(event.change);
            dirty = true;
        }
        if dirty {
            frame(plan, &page, &mut output);
        }
        sink.write_all(output.data())?;
    }
    Ok(())
}

pub fn video(dir: &Path, review: &Review, plan: &Plan) -> Result<(), String> {
    let mut child = Command::new("ffmpeg")
        .current_dir(dir)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{W}x{H}"),
            "-framerate",
            &FPS.to_string(),
            "-i",
            "pipe:0",
            "-i",
            "voice.wav",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "17",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
            "rendering.mp4",
        ])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot start FFmpeg ({e})"))?;
    let result = replay(review, plan, child.stdin.take().unwrap());
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("FFmpeg exited with {status}"));
    }
    result.map_err(|e| e.to_string())?;
    std::fs::rename(dir.join("rendering.mp4"), dir.join("review.mp4")).map_err(|e| e.to_string())
}
