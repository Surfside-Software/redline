#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod annotate;
mod document;
mod draft;
mod edit;
mod export;
mod ink;
mod leader;
mod navigation;
mod package;
mod raster;
mod recording;
mod review;
mod selection;
mod ui;
mod update;
mod view;

use document::{Plan, Point};
use edit::Gesture;
use ink::{Mark, Tool};
use package::{Delivery, Take};
use raster::Raster;
use recording::Session;
use review::{Board, History};
use rune::{AppSpec, CloseResponse, FileDialogOptions, TextEdit, Tx};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use view::Projection;

const DEFAULT_SIZE: (f32, f32) = (1360., 900.);
const COLORS: [[u8; 3]; 5] = [
    [224, 39, 66],
    [240, 132, 18],
    [252, 212, 54],
    [16, 157, 107],
    [26, 111, 239],
];
const WIDTHS: [f32; 3] = [1.8, 3., 5.];

struct Workspace {
    name: String,
    plan: Arc<Plan>,
    raster: Raster,
    board: Board,
    history: Vec<History>,
    next_id: u64,
    draft_error: Option<String>,
    edited_since_export: bool,
}

impl Workspace {
    fn load(path: &Path, drafts: Option<&Path>, page: Option<usize>) -> Result<Self, String> {
        let source = fs::read(path).map_err(|e| format!("Cannot open {}. {e}", path.display()))?;
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let plan = Arc::new(Plan::load(source)?);
        let mut draft_error = None;
        let saved = drafts.and_then(|root| {
            draft::read(root, &plan).unwrap_or_else(|e| {
                draft_error = Some(format!("Could not read the local draft. {e}"));
                None
            })
        });
        let mut board = saved.unwrap_or_else(|| Board::new(&plan.sheets));
        if let Some(number) = page {
            if !(1..=plan.sheets.len()).contains(&number) {
                return Err(format!("Choose a page from 1 to {}.", plan.sheets.len()));
            }
            board.active_page = number;
        }
        let raster = Raster::new(&plan, board.index())?;
        let history = plan.sheets.iter().map(|_| History::default()).collect();
        Ok(Self {
            name,
            plan,
            raster,
            next_id: board.next_id(),
            board,
            history,
            draft_error,
            edited_since_export: false,
        })
    }
}

#[derive(PartialEq, Default)]
enum Dialog {
    #[default]
    None,
    Note(Mark),
    Jump(usize),
    Help,
    Delivery,
    Settings,
    Error(String),
    Close,
    Unsaved,
    Clear,
}

// Only the editor view and its handlers access the active workspace.
struct ActivePlan(Option<Workspace>);

impl std::ops::Deref for ActivePlan {
    type Target = Workspace;
    fn deref(&self) -> &Workspace {
        self.0.as_ref().expect("editor requires an open plan")
    }
}
impl std::ops::DerefMut for ActivePlan {
    fn deref_mut(&mut self) -> &mut Workspace {
        self.0.as_mut().expect("editor requires an open plan")
    }
}

struct State {
    doc: ActivePlan,
    drafts: Option<PathBuf>,
    output: PathBuf,
    sidebar: bool,
    marks_tab: bool,
    tool: Tool,
    color: usize,
    width: usize,
    gesture: Gesture,
    styles: [(usize, usize); Tool::ALL.len()],
    navigation: navigation::Navigation,
    selected: Option<u64>,
    hover_note: Option<(u64, Point)>,
    space_pan: bool,
    area: Point,
    density: f32,
    dialog: Dialog,
    input: TextEdit,
    loading: rune::Latest<Result<Workspace, String>>,
    wake: rune::Waker,
    session: Option<Session>,
    scratch: Option<tempfile::TempDir>,
    take: Option<Arc<Take>>,
    include_take: bool,
    export: Option<recording::Export>,
    encoding: Option<u8>,
    delivery: Option<Delivery>,
    copied: bool,
    pending_scroll: bool,
    encoder_check: rune::Latest<Result<(), String>>,
}

impl State {
    fn new(doc: Option<Workspace>, output: PathBuf, drafts: Option<PathBuf>) -> Self {
        let dialog = doc
            .as_ref()
            .and_then(|d| d.draft_error.clone())
            .map(Dialog::Error)
            .unwrap_or_default();
        Self {
            doc: ActivePlan(doc),
            drafts,
            output,
            sidebar: true,
            marks_tab: false,
            tool: Tool::Pen,
            color: 0,
            width: 1,
            gesture: Gesture::None,
            styles: Tool::ALL.map(|tool| (if tool == Tool::Highlight { 2 } else { 0 }, 1)),
            navigation: navigation::Navigation::default(),
            selected: None,
            hover_note: None,
            space_pan: false,
            area: [1100., 744.],
            density: 1.,
            dialog,
            input: TextEdit::default(),
            loading: rune::Latest::default(),
            wake: Arc::new(|| {}),
            session: None,
            scratch: None,
            take: None,
            include_take: true,
            export: None,
            encoding: None,
            delivery: None,
            copied: false,
            pending_scroll: true,
            encoder_check: rune::Latest::default(),
        }
    }

    fn index(&self) -> usize {
        self.doc.board.index()
    }
    fn page(&self) -> usize {
        self.doc.board.active_page
    }
    fn paper(&self) -> Point {
        self.doc.plan.sheets[self.index()].size
    }
    fn projection(&self) -> Projection {
        self.doc.board.page().view.project(self.paper(), self.area)
    }
    fn history(&mut self) -> &mut History {
        let i = self.index();
        &mut self.doc.history[i]
    }
    fn busy(&self) -> bool {
        self.loading.is_busy() || self.encoder_check.is_busy() || self.export.is_some()
    }
    fn locked(&self) -> bool {
        self.busy() || self.session.is_some() || self.gesture != Gesture::None
    }
    fn dismiss(&mut self) {
        self.dialog = Dialog::None;
        self.input = TextEdit::default();
        self.copied = false;
    }
    fn error(&mut self, e: impl Into<String>) {
        let e = e.into();
        eprintln!("{e}");
        self.dialog = Dialog::Error(e);
    }
    fn save(&mut self) {
        if self.doc.0.is_some()
            && let Some(root) = &self.drafts
        {
            let error = draft::save(root, &self.doc.plan, &self.doc.board)
                .err()
                .map(|e| {
                    format!("Cannot save this local draft. Export the review before closing. {e}")
                });
            if let Some(message) = &error
                && self.doc.draft_error.is_none()
            {
                self.error(message);
            }
            self.doc.draft_error = error;
        }
    }
    fn unsaved(&self) -> bool {
        self.doc
            .0
            .as_ref()
            .is_some_and(|doc| doc.edited_since_export && doc.draft_error.is_some())
    }
    fn on_close(&mut self) {
        // Rune fast-exits after its native close hooks, skipping Drop on State.
        // Completed previews are temporary. An undelivered take still has
        // TempDir cleanup disabled so its recovery material survives.
        self.scratch = None;
    }
    fn request_close(&mut self) -> CloseResponse {
        if self.session.is_some() || self.export.is_some() {
            self.dialog = Dialog::Close;
            return CloseResponse::Defer;
        }
        self.save();
        if self.unsaved() {
            self.dialog = Dialog::Unsaved;
            CloseResponse::Defer
        } else {
            CloseResponse::Close
        }
    }
    fn open(&mut self, tx: &mut Tx) {
        if self.locked() {
            return;
        }
        let options = FileDialogOptions {
            title: "Open a plan".into(),
            ..Default::default()
        }
        .filter("Plans", &["pdf", "svg"]);
        tx.open_file(options, |s: &mut State, result, _| match result {
            Ok(Some(path)) => s.load(path),
            Ok(None) => {}
            Err(e) => s.error(format!(
                "Cannot open the file picker. Drop a PDF or SVG onto the plan. {}",
                e.0
            )),
        });
    }

    fn load(&mut self, path: PathBuf) {
        if self.locked() {
            return;
        }
        self.save();
        if self.unsaved() {
            self.error(
                "Export this review before switching plans. The local draft could not be saved.",
            );
            return;
        }
        self.dismiss();
        let drafts = self.drafts.clone();
        self.loading.request(path, move |path| {
            std::panic::catch_unwind(|| Workspace::load(&path, drafts.as_deref(), None))
                .unwrap_or_else(|_| Err("Cannot open this plan. The loader stopped.".into()))
        });
    }

    fn change_folder(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Save review packages in".into(),
            directory: Some(self.output.clone()),
            ..Default::default()
        };
        tx.open_folder(options, |s: &mut State, result, _| match result {
            Ok(Some(path)) => {
                s.output = path;
                if let Some(root) = &s.drafts
                    && let Some(base) = root.parent()
                    && let Err(e) = fs::create_dir_all(base).and_then(|_| {
                        fs::write(base.join("output.json"), serde_json::to_vec(&s.output)?)
                    })
                {
                    s.error(format!("The new folder applies to this session only. {e}"));
                }
            }
            Ok(None) => {}
            Err(e) => s.error(format!("Cannot open the folder picker. {}", e.0)),
        });
    }

    fn scroll_current(&mut self, tx: &mut Tx) {
        if self.sidebar && !self.marks_tab {
            tx.scroll_center_unless_visible_in("pages", format!("page-{}", self.page()));
            self.pending_scroll = false;
        }
    }
}

fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    let mut changed = s.poll_recording(tx);
    if let Some(result) = s.loading.take() {
        match result {
            Ok(doc) => {
                doc.raster.set_waker(s.wake.clone());
                s.doc = ActivePlan(Some(doc));
                s.navigation = navigation::Navigation::default();
                s.selected = None;
                s.hover_note = None;
                s.space_pan = false;
                s.take = None;
                s.scratch = None;
                s.delivery = None;
                s.dialog = s
                    .doc
                    .draft_error
                    .clone()
                    .map(Dialog::Error)
                    .unwrap_or_default();
                s.gesture = Gesture::None;
                s.marks_tab = false;
                s.pending_scroll = true;
                tx.scroll_to_instant("pages", 0., 0.);
            }
            Err(e) => s.error(e),
        }
        changed = true;
    }
    if s.doc.0.is_none() {
        return changed;
    }
    if s.pending_scroll {
        s.scroll_current(tx);
    }
    let visible = s.visible();
    let doc = &mut *s.doc;
    match doc
        .raster
        .tick(&doc.plan, &visible, s.density, s.sidebar && !s.marks_tab)
    {
        Ok(redraw) => changed |= redraw,
        Err(e) => {
            s.error(e);
            changed = true;
        }
    }
    if s.session.is_some() || s.export.is_some() {
        tx.wake_after(Duration::from_millis(65));
    }
    changed
}

fn main() -> Result<(), String> {
    rune::set_app_id("com.surfside.Redline");
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    #[cfg(not(windows))]
    rune::set_app_icon(include_bytes!("../assets/redline.png").to_vec())?;
    let mut args = std::env::args_os().skip(1);
    let mut path = None;
    let mut page = None;
    let mut native_args = Vec::new();
    let mut headless = false;
    let mut output = None;
    while let Some(arg) = args.next() {
        match arg.to_string_lossy().as_ref() {
            "--page" => {
                page = Some(
                    args.next()
                        .and_then(|n| n.to_string_lossy().parse().ok())
                        .ok_or("Use --page followed by a page number.")?,
                )
            }
            "--output" => {
                output = Some(PathBuf::from(
                    args.next().ok_or("Provide a directory after --output.")?,
                ))
            }
            "--help" | "-h" => {
                println!("redline [plan.pdf | drawing.svg] [--page N] [--output DIRECTORY]");
                return Ok(());
            }
            // A plan may precede or follow our options. After the first Rune
            // flag, forward its operands (such as a snapshot path) untouched.
            value if native_args.is_empty() && !value.starts_with('-') => {
                if path.replace(PathBuf::from(arg)).is_some() {
                    return Err("Open one plan at a time.".into());
                }
            }
            _ => {
                headless |= arg == "--snap" || arg == "--script";
                native_args.push(arg.to_string_lossy().into_owned());
            }
        }
    }
    let mut updates = if headless {
        None
    } else {
        update::Updates::new()
    };
    if updates.as_ref().is_some_and(update::Updates::forward) {
        return Ok(());
    }
    let data = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Redline");
    let drafts = (!headless).then(|| data.join("drafts"));
    let folder = output
        .or_else(|| {
            fs::read(data.join("output.json"))
                .ok()
                .and_then(|s| serde_json::from_slice(&s).ok())
        })
        .unwrap_or_else(|| {
            dirs::document_dir()
                .or_else(dirs::home_dir)
                .unwrap_or_else(|| PathBuf::from("."))
                .join("Redline")
        });
    let mut issue = None;
    let doc = match path {
        Some(path) => match Workspace::load(&path, drafts.as_deref(), page) {
            Ok(doc) => Some(doc),
            Err(e) if headless => return Err(e),
            Err(e) => {
                issue = Some(e);
                None
            }
        },
        None if page.is_some() => return Err("Provide a plan with --page.".into()),
        None => None,
    };
    let mut state = State::new(doc, folder, drafts);
    if let Some(e) = issue {
        state.error(e);
    }
    app(state)
        .args(native_args)
        .on_frame_drawn(move |_| {
            if let Some(updates) = updates.take() {
                updates.start();
            }
        })
        .on_close_request(|s, _| s.request_close())
        .on_close(|s, _| s.on_close())
        .run();
    Ok(())
}

fn app(state: State) -> rune::App<State> {
    let spec = AppSpec {
        min_size: Some((800., 520.)),
        setup: Some(|s: &mut State, wake| {
            if let Some(doc) = &s.doc.0 {
                doc.raster.set_waker(wake.clone());
            }
            s.loading.set_waker(wake.clone());
            s.encoder_check.set_waker(wake.clone());
            s.wake = wake;
        }),
        poll: Some(poll),
        ..AppSpec::without_init("Redline", DEFAULT_SIZE, ui::view)
    };
    spec.with_state(state)
        .settle_ready(Duration::from_secs(10), |s| {
            !s.busy() && s.doc.0.as_ref().is_none_or(|d| !d.raster.rendering())
        })
        .on_key_capture(edit::on_key)
        .on_key_up_capture(edit::key_up)
        .on_focus(|s, focused, _| {
            if !focused && s.doc.0.is_some() {
                s.release_holds();
            }
        })
}

#[cfg(test)]
mod tests;
