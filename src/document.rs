//! Immutable source snapshot, PDF page geometry and bounded region rendering.
use pdfium_render::prelude::{
    PdfBitmap, PdfBitmapFormat, PdfDocument, PdfDocumentMetadataTagType, PdfPage, PdfRect,
    PdfRenderConfig, Pdfium, PdfiumError, PdfiumInternalError,
};
use resvg::{
    tiny_skia::{Color, Pixmap, Transform},
    usvg,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::Cursor,
    sync::{Arc, Mutex, OnceLock},
};

pub type Point = [f32; 2];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sheet {
    pub number: usize,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub size: Point,
    /// Displayed top-left coordinates to original PDF user space (including /Rotate and CropBox).
    pub to_pdf: Option<[f32; 6]>,
}

impl Sheet {
    fn validate(&self) -> Result<(), String> {
        if self
            .size
            .iter()
            .all(|v| v.is_finite() && *v > 0. && *v < 10_000_000.)
        {
            Ok(())
        } else {
            Err(format!("Sheet {} has an invalid size.", self.number))
        }
    }
}

enum Format {
    Pdf(Option<Box<PdfDocument<'static>>>),
    Svg(Box<usvg::Tree>),
}

// PDFium uses process-global font and bitmap caches. Even distinct documents
// must never enter the native library concurrently, including destruction.
static PDF_ACCESS: Mutex<()> = Mutex::new(());

impl Drop for Format {
    fn drop(&mut self) {
        if let Self::Pdf(doc) = self {
            let _guard = PDF_ACCESS.lock().unwrap_or_else(|err| err.into_inner());
            drop(doc.take());
        }
    }
}

pub struct Plan {
    pub source: Arc<[u8]>,
    pub sheets: Vec<Sheet>,
    pub hash: String,
    format: Format,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Region {
    pub full: [u32; 2],
    pub origin: [u32; 2],
    pub size: [u32; 2],
}

impl Region {
    pub fn fit([w, h]: Point, longest: u32) -> Self {
        let scale = longest as f32 / w.max(h);
        let size = [w, h].map(|v| (v * scale).round().max(1.) as u32);
        Self {
            full: size,
            origin: [0, 0],
            size,
        }
    }
}

fn pdfium() -> Result<&'static Pdfium, String> {
    static ENGINE: OnceLock<Result<Pdfium, String>> = OnceLock::new();
    ENGINE
        .get_or_init(|| {
            pdfium_bundled::bind_bundled().map_err(|e| format!("PDFium could not start. {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

// TSDraft's plain ARCH D layout and plan-set example plot the sheet ID as
// text. Require both field captions in their template cells before using it.
// The rectangles below are in paper inches, from the drawing's bottom left.
fn tsdraft_fields(page: &PdfPage<'_>) -> Option<(String, Option<String>)> {
    if (page.width().value - 2592.).abs() > 0.5 || (page.height().value - 1728.).abs() > 0.5 {
        return None;
    }
    let text = page.text().ok()?;
    let cell = |left: f32, bottom: f32, right: f32, top: f32| {
        text.inside_rect(PdfRect::new_from_values(
            bottom * 72.,
            left * 72.,
            top * 72.,
            right * 72.,
        ))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
    };
    let (label, title) = if cell(32., 7.8, 35.5, 8.1) == "SHEET TITLE"
        && cell(32., 3.7, 35.5, 4.) == "SHEET NUMBER"
    {
        (cell(32., 1.1, 35.5, 3.6), cell(32., 5., 35.5, 7.77))
    } else if cell(31., 2.68, 35.5, 2.9) == "SHEET TITLE" && cell(33.75, 1.86, 35.5, 2.1) == "SHEET"
    {
        (cell(33.75, 0.5, 35.5, 1.85), cell(31., 2.1, 35.5, 2.65))
    } else {
        return None;
    };
    if label.len() > 24
        || !label.chars().any(|c| c.is_ascii_digit())
        || !label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._".contains(c))
    {
        return None;
    }
    let named = title.chars().any(|c| c.is_alphabetic());
    Some((label, named.then_some(title)))
}

fn pdf_sheet(page: &PdfPage<'_>, number: usize) -> Result<Sheet, String> {
    let size = [page.width().value, page.height().value];
    let label = page
        .label()
        .map(|s| s.trim_matches(['\0', ' ']))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| number.to_string());
    let mut sheet = Sheet {
        number,
        label,
        title: None,
        size,
        to_pdf: None,
    };
    sheet.validate()?;
    // Sample the inverse display transform at three corners. This also handles negative origins.
    let config = PdfRenderConfig::new().set_fixed_size(8192, 8192);
    let corner = |x, y| {
        page.pixels_to_points(x, y, &config)
            .map(|(x, y)| [x.value, y.value])
            .map_err(|e| format!("Cannot map page {number}. {e}"))
    };
    let [x, y] = corner(0, 0)?;
    let right = corner(8192, 0)?;
    let bottom = corner(0, 8192)?;
    let matrix = [
        (right[0] - x) / size[0],
        (right[1] - y) / size[0],
        (bottom[0] - x) / size[1],
        (bottom[1] - y) / size[1],
        x,
        y,
    ];
    if matrix.iter().any(|v| !v.is_finite()) {
        return Err(format!("Page {number} has invalid coordinates."));
    }
    sheet.to_pdf = Some(matrix);
    Ok(sheet)
}

impl Plan {
    pub fn load(bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.is_empty() {
            return Err("This file is empty. Open a PDF or SVG plan.".into());
        }
        let source: Arc<[u8]> = bytes.into();
        let hash = Sha256::digest(&source)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let (format, sheets) = if source[..source.len().min(1024)]
            .windows(5)
            .any(|w| w == b"%PDF-")
        {
            let _guard = PDF_ACCESS.lock().map_err(|_| "PDF renderer stopped")?;
            let doc = pdfium()?
                .load_pdf_from_reader(Cursor::new(source.clone()), None)
                .map_err(|e| match e {
                    PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                        "This PDF needs a password. Open an unlocked copy.".to_string()
                    }
                    PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::FormatError) => {
                        "This PDF appears damaged or incomplete. Try opening another copy.".into()
                    }
                    _ => format!("Cannot read this PDF. {e}"),
                })?;
            let count = doc.pages().len();
            if count <= 0 {
                return Err("This PDF has no sheets.".into());
            }
            if count > 10000 {
                return Err("Open a set of 10,000 sheets or fewer.".into());
            }
            let tsdraft = doc
                .metadata()
                .get(PdfDocumentMetadataTagType::Producer)
                .is_some_and(|p| p.value().eq_ignore_ascii_case("tsdraft"));
            let mut sheets = Vec::with_capacity(count as usize);
            for index in 0..count {
                let page = doc
                    .pages()
                    .get(index)
                    .map_err(|e| format!("Cannot open page {}. {e}", index + 1))?;
                sheets.push(pdf_sheet(&page, index as usize + 1)?);
            }
            // Pull local outline titles only. No bookmark action is ever executed.
            for b in doc.bookmarks().iter().take(20000) {
                let index = b
                    .destination()
                    .and_then(|d| d.page_index().ok())
                    .or_else(|| {
                        b.action()?
                            .as_local_destination_action()?
                            .destination()
                            .ok()?
                            .page_index()
                            .ok()
                    });
                if let Some(i) = index
                    && let Some(s) = sheets.get_mut(i as usize)
                    && let Some(t) = b.title()
                    && s.title.is_none()
                {
                    let title = t.trim_matches([' ', char::from(0)]);
                    if !title.is_empty() && title != s.label {
                        s.title = Some(title.into());
                    }
                }
            }
            // TSDraft often uses just the sheet ID for both the bookmark and
            // page label. Never replace conflicting explicit metadata.
            if tsdraft {
                for s in sheets.iter_mut().filter(|s| s.title.is_none()) {
                    if let Ok(page) = doc.pages().get((s.number - 1) as i32)
                        && let Some((id, title)) = tsdraft_fields(&page)
                        && (s.label == id || page.label().is_none_or(|l| l.trim().is_empty()))
                    {
                        s.label = id;
                        s.title = title;
                    }
                }
            }
            (Format::Pdf(Some(Box::new(doc))), sheets)
        } else {
            let tree = svg(&source)?;
            let sheet = Sheet {
                number: 1,
                title: None,
                label: "1".to_string(),
                size: [tree.size().width(), tree.size().height()],
                to_pdf: None,
            };
            sheet.validate()?;
            (Format::Svg(Box::new(tree)), vec![sheet])
        };
        Ok(Self {
            source,
            sheets,
            hash,
            format,
        })
    }

    pub fn is_pdf(&self) -> bool {
        matches!(&self.format, Format::Pdf(_))
    }
    pub fn source_name(&self) -> &'static str {
        if self.is_pdf() {
            "source.pdf"
        } else {
            "sheet.svg"
        }
    }

    pub fn render(&self, index: usize, region: Region) -> Result<Pixmap, String> {
        let [w, h] = region.size;
        let [x, y] = region.origin;
        let [fw, fh] = region.full;
        let sheet = self.sheets.get(index).ok_or("No such sheet")?;
        if w == 0
            || h == 0
            || fw > 4_000_000
            || fh > 4_000_000
            || x.saturating_add(w) > fw
            || y.saturating_add(h) > fh
            || u64::from(w) * u64::from(h) > 16_777_216
        {
            return Err("Invalid render region.".into());
        }
        let mut pix = Pixmap::new(w, h).ok_or("Image too large")?;
        match &self.format {
            Format::Pdf(file) => {
                let _guard = PDF_ACCESS.lock().map_err(|_| "PDF renderer stopped")?;
                let file = file.as_deref().ok_or("PDF is closed")?;
                let page = file.pages().get(index as i32).map_err(|e| e.to_string())?;
                let config = PdfRenderConfig::new()
                    .set_fixed_size(fw as i32, fh as i32)
                    .set_origin(-(x as i32), -(y as i32))
                    .set_reverse_byte_order(true)
                    .limit_render_image_cache_size(true);
                // Render RGBA directly into the owned pixmap. The bitmap borrows its buffer.
                let mut bitmap = PdfBitmap::from_bytes(
                    w as i32,
                    h as i32,
                    PdfBitmapFormat::BGRA,
                    pix.data_mut(),
                )
                .map_err(|e| e.to_string())?;
                page.render_into_bitmap_with_config(&mut bitmap, &config)
                    .map_err(|e| e.to_string())?;
            }
            Format::Svg(tree) => {
                pix.fill(Color::WHITE);
                let transform = Transform::from_row(
                    fw as f32 / sheet.size[0],
                    0.,
                    0.,
                    fh as f32 / sheet.size[1],
                    -(x as f32),
                    -(y as f32),
                );
                resvg::render(tree, transform, &mut pix.as_mut());
            }
        }
        Ok(pix)
    }
}

fn svg(source: &[u8]) -> Result<usvg::Tree, String> {
    let mut options = usvg::Options::default();
    let db = options.fontdb_mut();
    db.load_system_fonts();
    // fontdb's defaults can name fonts missing on Linux. usvg silently
    // omits labels if neither the requested face nor the generic exists.
    let family = |names: &[&'static str]| {
        names.iter().copied().find(|name| {
            db.faces()
                .any(|face| face.families.iter().any(|(family, _)| family == name))
        })
    };
    let sans = family(&[
        "Arial",
        "Liberation Sans",
        "DejaVu Sans",
        "Noto Sans",
        "Segoe UI",
    ]);
    let mono = family(&[
        "Consolas",
        "Liberation Mono",
        "DejaVu Sans Mono",
        "Noto Sans Mono",
    ]);
    let serif = family(&[
        "Times New Roman",
        "Liberation Serif",
        "DejaVu Serif",
        "Noto Serif",
    ]);
    if let Some(name) = sans {
        db.set_sans_serif_family(name);
    }
    if let Some(name) = mono.or(sans) {
        db.set_monospace_family(name);
    }
    if let Some(name) = serif.or(sans) {
        db.set_serif_family(name);
    }
    // Review only embedded content. Do not follow filesystem links in a sheet.
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    usvg::Tree::from_data(source, &options).map_err(|e| format!("Open a valid PDF or SVG. {e}"))
}
