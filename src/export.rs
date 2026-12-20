//! Replay the plan viewport at the microphone clock. Window chrome, dialogs and
//! other apps never enter the recording.
use crate::{
    document::Plan,
    review::{Board, Timeline},
    view::Projection,
};
use resvg::tiny_skia::*;
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

const FPS: u64 = 24;

fn background(plan: &Plan, index: usize, p: Projection, dst: &mut Pixmap) -> Result<(), String> {
    if let Some(region) = p.region(1., 0) {
        let pix = plan.render(index, region)?;
        let [x, y, _, _] = p.place(region);
        dst.draw_pixmap(
            x.round() as i32,
            y.round() as i32,
            pix.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    Ok(())
}

fn overlay(dst: &mut Pixmap, marks: &[crate::Mark], cursor: Option<crate::Point>, p: Projection) {
    let mut paint = Paint::default();
    for mark in marks {
        let [r, g, b] = mark.rgb;
        paint.set_color_rgba8(r, g, b, mark.alpha());
        let ink = mark.geometry(Some(p));
        let stroke = Stroke {
            width: (ink.width * p.scale).max(0.25),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        let mut path = PathBuilder::new();
        for line in ink.paths {
            let mut iter = line.into_iter().map(|v| p.screen(v));
            if let Some([x, y]) = iter.next() {
                path.move_to(x, y);
            }
            for [x, y] in iter {
                path.line_to(x, y);
            }
        }
        if let Some(path) = path.finish() {
            dst.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
        if mark.tool == crate::Tool::MLeader {
            let mut text = PathBuilder::new();
            for contour in mark.lettering() {
                for (i, point) in contour.into_iter().enumerate() {
                    let [x, y] = p.screen(point);
                    if i == 0 {
                        text.move_to(x, y);
                    } else {
                        text.line_to(x, y);
                    }
                }
                text.close();
            }
            if let Some(path) = text.finish() {
                dst.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
    }
    if let Some(point) = cursor {
        let [x, y] = p.screen(point);
        for (radius, rgba) in [
            (15., [0, 114, 227, 52]),
            (7., [255, 255, 255, 255]),
            (5., [0, 104, 232, 255]),
        ] {
            if let Some(dot) = PathBuilder::from_circle(x, y, radius) {
                paint.set_color_rgba8(rgba[0], rgba[1], rgba[2], rgba[3]);
                dst.fill_path(&dot, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
    }
}

pub fn preview(plan: &Plan, board: &Board, page: usize) -> Result<Vec<u8>, String> {
    let size = plan.sheets[page - 1].size;
    let region = crate::document::Region::fit(size, 2400);
    let mut pix = plan.render(page - 1, region)?;
    let p = crate::view::View::fit(size).project(size, region.size.map(|v| v as f32));
    overlay(&mut pix, &board.layers[page - 1].marks, None, p);
    pix.encode_png().map_err(|e| e.to_string())
}

fn replay(
    timeline: &Timeline,
    plan: &Plan,
    mut sink: impl Write,
    progress: impl Fn(u8),
) -> Result<(), String> {
    let mut board = timeline.initial.clone();
    let mut events = timeline.events.iter().peekable();
    let [w, h] = timeline.viewport;
    let mut base = Pixmap::new(w, h).ok_or("Invalid recording dimensions")?;
    let mut output = base.clone();
    let mut last_view = None;
    let count = (timeline.duration_ms * FPS).div_ceil(1000).max(1);
    let mut reported = 0;
    for i in 0..count {
        let ms = if i + 1 == count {
            timeline.duration_ms
        } else {
            i * 1000 / FPS
        };
        let mut changed = i == 0;
        while let Some(e) = events.next_if(|e| e.ms <= ms) {
            board.apply(e.page, &e.change);
            changed = true;
        }
        if changed {
            let camera = (board.index(), board.page().view, board.single_page);
            let pages = board.visible(&plan.sheets, [w as f32, h as f32]);
            if last_view != Some(camera) {
                base.fill(Color::from_rgba8(34, 37, 42, 255));
                for &(index, p) in &pages {
                    background(plan, index, p, &mut base)?;
                }
                last_view = Some(camera);
            }
            output.data_mut().copy_from_slice(base.data());
            for (index, p) in pages.into_iter().rev() {
                let marks = if board.hidden {
                    &[][..]
                } else {
                    &board.layers[index].marks
                };
                let cursor = board.cursor.filter(|_| index == board.index());
                overlay(&mut output, marks, cursor, p);
            }
        }
        sink.write_all(output.data())
            .map_err(|e| format!("Could not write video frame. {e}"))?;
        let percent = ((i + 1) * 100 / count) as u8;
        if percent > reported {
            progress(percent);
            reported = percent;
        }
    }
    Ok(())
}

fn ffmpeg() -> Command {
    let mut command = Command::new("ffmpeg");
    if let Ok(path) = std::env::current_exe() {
        let local = path.with_file_name(if cfg!(windows) {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        });
        if local.is_file() {
            command = Command::new(local);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
}

fn encoder_error(reason: &str) -> String {
    #[cfg(windows)]
    let fix = "Extract the entire Redline ZIP again and keep ffmpeg.exe beside redline.exe.";
    #[cfg(not(windows))]
    let fix = "Install FFmpeg with libx264 and AAC on PATH or beside Redline.";
    format!("{reason} {fix} You can still export without narration.")
}

pub fn check_encoder() -> Result<(), String> {
    let info = ffmpeg()
        .args(["-hide_banner", "-encoders"])
        .output()
        .map_err(|e| encoder_error(&format!("Cannot start FFmpeg. {e}")))?;
    let encoders = String::from_utf8_lossy(&info.stdout);
    if !info.status.success() || !encoders.contains(" libx264 ") || !encoders.contains(" aac ") {
        return Err(encoder_error(
            "FFmpeg could not provide H.264 and AAC encoding.",
        ));
    }
    Ok(())
}

pub fn video(
    dir: &Path,
    timeline: &Timeline,
    plan: &Plan,
    progress: impl Fn(u8),
) -> Result<(), String> {
    let [w, h] = timeline.viewport;
    let mut child = ffmpeg()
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
            &format!("{w}x{h}"),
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
        .map_err(|e| encoder_error(&format!("Cannot start FFmpeg. {e}")))?;
    let result = replay(timeline, plan, child.stdin.take().unwrap(), progress);
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("FFmpeg could not encode the review ({status})."));
    }
    result?;
    std::fs::rename(dir.join("rendering.mp4"), dir.join("review.mp4")).map_err(|e| e.to_string())
}
