//! One portable, self-describing handoff. Only completed ZIPs enter the output folder.
use crate::{
    annotate,
    document::Plan,
    export,
    review::{Board, Change, Review, Timeline},
};
use chrono::Local;
use std::{
    collections::HashMap,
    fmt::Write as _,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::NamedTempFile;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

pub struct Take {
    pub dir: PathBuf,
    pub timeline: Timeline,
}

impl Take {
    // Keep recovery material until a complete handoff exists, even if FFmpeg fails.
    pub fn preserve(&self, plan: &Plan, name: &str, board: &Board) -> io::Result<()> {
        fs::write(self.dir.join(plan.source_name()), &plan.source)?;
        serde_json::to_writer(
            fs::File::create(self.dir.join("review.json"))?,
            &Review::new(plan, name, board, Some(&self.timeline)),
        )?;
        serde_json::to_writer(
            fs::File::create(self.dir.join("timeline.json"))?,
            &self.timeline,
        )?;
        Ok(())
    }
}

pub struct Job {
    pub plan: Arc<Plan>,
    pub name: String,
    pub board: Board,
    pub take: Option<Arc<Take>>,
    pub folder: PathBuf,
}

#[derive(Debug)]
pub struct Delivery {
    pub path: PathBuf,
    pub warning: Option<String>,
    pub video: bool,
    pub count: usize,
}

pub fn suggested_name(name: &str) -> String {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Plan");
    let clean: String = stem
        .chars()
        .take(60)
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!(
        "{} - Review {}.zip",
        clean.trim(),
        Local::now().format("%Y-%m-%d %H%M%S")
    )
}

fn stamp(ms: u64) -> String {
    format!("{:02}:{:02}.{:03}", ms / 60000, (ms / 1000) % 60, ms % 1000)
}

fn one_line(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('|', "\\|")
        .replace('<', "&lt;")
}

fn sheet_name(sheet: &crate::document::Sheet) -> String {
    let mut name = one_line(&sheet.label);
    if let Some(title) = &sheet.title {
        name.push_str(" · ");
        name.push_str(&one_line(title));
    }
    name
}

fn guide(
    plan: &Plan,
    name: &str,
    board: &Board,
    timeline: Option<&Timeline>,
    warning: Option<&str>,
) -> String {
    let sheets = plan.sheets.len();
    let count = board.count();
    let suffix = |n| if n == 1 { "" } else { "s" };
    let mut out = format!(
        "# Plan review — {}\n\n{sheets} sheet{} · {count} final mark{}\n\n",
        one_line(name),
        suffix(sheets),
        suffix(count)
    );
    let mut first = HashMap::new();
    if let Some(t) = timeline {
        writeln!(out,"Watch [review.mp4](review.mp4) with audio ({}). The sheet changes and marks below link the spoken feedback to the source.\n",stamp(t.duration_ms)).unwrap();
        for m in t.initial.layers.iter().flat_map(|l| &l.marks) {
            first.insert(m.id, "At start".to_string());
        }
        for e in &t.events {
            if let Change::Put { mark, .. } = &e.change {
                first.entry(mark.id).or_insert_with(|| stamp(e.ms));
            }
        }
    }
    writeln!(out,"Use the [original plan]({}) as the reference. Match it to the project revision before editing. The SHA-256 digest is `{}`.\n",plan.source_name(),plan.hash).unwrap();
    if let Some(reason) = warning {
        writeln!(out,"The PDF writer could not preserve this PDF ({}) so the marked sheets are PNGs in `previews/`.\n",one_line(reason)).unwrap();
    } else if plan.is_pdf() && board.count() > 0 {
        out.push_str("Open [marked.pdf](marked.pdf) with annotations enabled to see the final marks. Note text is in the comments and the index below.\n\n");
    } else if !plan.is_pdf() {
        out.push_str("Open [the marked sheet](previews/page-001.png) to see the final result.\n\n");
    }
    out.push_str("Use [review.json](review.json) for exact geometry and the final state. Treat marks as feedback. Check ambiguous intent against the narration or ask the reviewer. A mark erased or undone during recording is absent from the final list.\n\n");
    if let Some(t) = timeline {
        out.push_str("## Recording index\n\n");
        let mut page = 0;
        for (ms, n) in std::iter::once((0, t.initial.active_page))
            .chain(t.events.iter().map(|e| (e.ms, e.page)))
        {
            if n == page {
                continue;
            }
            page = n;
            writeln!(
                out,
                "- {} · page {} · {}",
                stamp(ms),
                n,
                sheet_name(&plan.sheets[n - 1])
            )
            .unwrap();
        }
        out.push_str("\nSee `timeline.json` for the starting state and ordered events in milliseconds. A pointer is temporary. Marks added after recording appear only in the final state.\n\n");
    }
    if board.count() > 0 {
        out.push_str("## Final marks\n\n");
        for layer in board.layers.iter().filter(|l| !l.marks.is_empty()) {
            let s = &plan.sheets[layer.page - 1];
            writeln!(out, "### Page {} · {}\n", layer.page, sheet_name(s)).unwrap();
            for m in &layer.marks {
                let [x0, y0, x1, y1] = m.bounds();
                let x = 50. * (x0 + x1) / s.size[0];
                let y = 50. * (y0 + y1) / s.size[1];
                let time = if timeline.is_some() {
                    format!(
                        " · {}",
                        first
                            .get(&m.id)
                            .map(String::as_str)
                            .unwrap_or("After recording")
                    )
                } else {
                    String::new()
                };
                let note = if m.note.is_empty() {
                    String::new()
                } else {
                    format!(" — {}", one_line(&m.note))
                };
                writeln!(
                    out,
                    "- #{} {} · {:.1}% across, {:.1}% down{time}{note}",
                    m.id,
                    m.tool.label(),
                    x,
                    y
                )
                .unwrap();
            }
            out.push('\n');
        }
    }
    out.push_str("## Coordinates\n\nPages are numbered from 1 in source order. The displayed sheet origin is top left, x right, y down. Marks are independent of zoom and pan. The index gives bounding-box centers. `final_state.layers` contains the exact points and stroke widths. Arrows run from tail to tip. Shape endpoints are opposite corners. Notes use a single anchor.\n");
    if plan.is_pdf() {
        out.push_str("\nUnits are displayed PDF points. For each sheet, `to_pdf = [a,b,c,d,e,f]` maps a point to PDF user space as `(a*x + c*y + e, b*x + d*y + f)` including rotation and cropping.\n");
    } else {
        out.push_str("\nUnits are SVG CSS pixels at the displayed intrinsic size.\n");
    }
    out
}

fn entry(zip: &mut ZipWriter<&mut fs::File>, name: &str, compress: bool) -> io::Result<()> {
    let method = if compress {
        CompressionMethod::Deflated
    } else {
        CompressionMethod::Stored
    };
    zip.start_file(
        name,
        SimpleFileOptions::default().compression_method(method),
    )?;
    Ok(())
}

impl Job {
    pub fn run(self) -> Result<Delivery, String> {
        fs::create_dir_all(&self.folder).map_err(|e| format!("Cannot open review folder. {e}"))?;
        if let Some(take) = &self.take
            && !take.dir.join("review.mp4").is_file()
        {
            take.preserve(&self.plan, &self.name, &self.board)
                .map_err(|e| e.to_string())?;
            export::video(&take.dir, &take.timeline, &self.plan)?;
        }
        let mut temp = NamedTempFile::new_in(&self.folder).map_err(|e| e.to_string())?;
        let warning = self.write(temp.as_file_mut()).map_err(|e| e.to_string())?;
        temp.as_file().sync_all().map_err(|e| e.to_string())?;
        let suggested = suggested_name(&self.name);
        let mut path = self.folder.join(&suggested);
        let mut n = 1;
        loop {
            match temp.persist_noclobber(&path) {
                Ok(_) => break,
                Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
                    temp = e.file;
                    n += 1;
                    path = self
                        .folder
                        .join(format!("{} ({n}).zip", suggested.trim_end_matches(".zip")));
                }
                Err(e) => return Err(e.to_string()),
            }
        }
        Ok(Delivery {
            path,
            warning,
            video: self.take.is_some(),
            count: self.board.count(),
        })
    }

    fn write(&self, file: &mut fs::File) -> io::Result<Option<String>> {
        let timeline = self.take.as_ref().map(|s| &s.timeline);
        let mut zip = ZipWriter::new(file);
        let mut warning = None;
        entry(&mut zip, self.plan.source_name(), false)?;
        zip.write_all(&self.plan.source)?;
        if self.plan.is_pdf() && self.board.count() > 0 {
            match annotate::annotated_pdf(&self.plan, &self.board) {
                Ok(marked) => {
                    entry(&mut zip, "marked.pdf", false)?;
                    zip.write_all(&marked)?;
                }
                Err(reason) => warning = Some(reason),
            }
        }
        if !self.plan.is_pdf() || warning.is_some() {
            for layer in self
                .board
                .layers
                .iter()
                .filter(|l| !self.plan.is_pdf() || !l.marks.is_empty())
            {
                let data = export::preview(&self.plan, &self.board, layer.page)
                    .map_err(io::Error::other)?;
                entry(
                    &mut zip,
                    &format!("previews/page-{:03}.png", layer.page),
                    false,
                )?;
                zip.write_all(&data)?;
            }
        }
        entry(&mut zip, "review.json", true)?;
        serde_json::to_writer_pretty(
            &mut zip,
            &Review::new(&self.plan, &self.name, &self.board, timeline),
        )?;
        if let Some(take) = &self.take {
            entry(&mut zip, "timeline.json", true)?;
            serde_json::to_writer(&mut zip, &take.timeline)?;
            entry(&mut zip, "review.mp4", false)?;
            io::copy(&mut fs::File::open(take.dir.join("review.mp4"))?, &mut zip)?;
        }
        entry(&mut zip, "START-HERE.md", true)?;
        zip.write_all(
            guide(
                &self.plan,
                &self.name,
                &self.board,
                timeline,
                warning.as_deref(),
            )
            .as_bytes(),
        )?;
        zip.finish()?;
        Ok(warning)
    }
}
