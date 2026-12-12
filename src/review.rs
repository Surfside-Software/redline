//! Record changes in displayed sheet units, using the microphone clock for the timeline.
use crate::{
    document::{Plan, Point, Sheet},
    ink::Mark,
    view::View,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Layer {
    pub page: usize,
    pub view: View,
    pub marks: Vec<Mark>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Board {
    pub active_page: usize,
    #[serde(default)]
    pub single_page: bool,
    #[serde(skip)]
    pub hidden: bool,
    pub layers: Vec<Layer>,
    #[serde(skip)]
    pub cursor: Option<Point>,
}

impl Board {
    pub fn new(sheets: &[Sheet]) -> Self {
        Self {
            active_page: 1,
            single_page: false,
            hidden: false,
            layers: sheets
                .iter()
                .map(|s| Layer {
                    page: s.number,
                    view: View::fit(s.size),
                    marks: vec![],
                })
                .collect(),
            cursor: None,
        }
    }
    pub fn index(&self) -> usize {
        self.active_page - 1
    }
    pub fn page(&self) -> &Layer {
        &self.layers[self.index()]
    }
    pub fn count(&self) -> usize {
        self.layers.iter().map(|p| p.marks.len()).sum()
    }
    pub fn next_id(&self) -> u64 {
        self.layers
            .iter()
            .flat_map(|p| &p.marks)
            .map(|m| m.id)
            .max()
            .unwrap_or(0)
            + 1
    }

    pub fn apply(&mut self, page: usize, change: &Change) {
        if self.active_page != page {
            self.cursor = None;
        }
        self.active_page = page;
        let layer = &mut self.layers[page - 1];
        match change {
            Change::Visit => self.cursor = None,
            Change::SinglePage(single) => self.single_page = *single,
            Change::HideMarks(hidden) => self.hidden = *hidden,
            Change::Replace(mark) => {
                if let Some(m) = layer.marks.iter_mut().find(|m| m.id == mark.id) {
                    *m = mark.clone();
                }
            }
            Change::View(v) => {
                self.cursor = None;
                layer.view = *v;
            }
            Change::Pointer(p) => self.cursor = Some(*p),
            Change::HidePointer => self.cursor = None,
            Change::Put { mark, index } => {
                self.cursor = None;
                layer.marks.insert(*index, mark.clone());
            }
            Change::Draw { at, straight } => {
                if let Some(mark) = layer.marks.last_mut() {
                    if *straight {
                        mark.points.truncate(1);
                    }
                    mark.extend(*at);
                }
                self.cursor = Some(*at);
            }
            Change::EditNote { id, text } => {
                if let Some(mark) = layer.marks.iter_mut().find(|m| m.id == *id) {
                    mark.note = text.clone();
                }
            }
            Change::Remove { id } => {
                if let Some(i) = layer.marks.iter().position(|m| m.id == *id) {
                    layer.marks.remove(i);
                }
                self.cursor = None;
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case", tag = "type", content = "data")]
pub enum Change {
    Visit,
    View(View),
    Pointer(Point),
    HidePointer,
    Put {
        index: usize,
        mark: Mark,
    },
    Draw {
        at: Point,
        #[serde(default)]
        straight: bool,
    },
    Replace(Mark),
    SinglePage(bool),
    HideMarks(bool),
    Remove {
        id: u64,
    },
    EditNote {
        id: u64,
        text: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub ms: u64,
    /// One-based source page, including when jumping back to a previously viewed sheet.
    pub page: usize,
    #[serde(flatten)]
    pub change: Change,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Timeline {
    pub viewport: [u32; 2],
    pub initial: Board,
    pub events: Vec<Event>,
    pub duration_ms: u64,
}

impl Timeline {
    pub fn new(viewport: [u32; 2], mut initial: Board) -> Self {
        initial.cursor = None;
        Self {
            viewport,
            initial,
            events: vec![],
            duration_ms: 0,
        }
    }
    pub fn record(&mut self, ms: u64, page: usize, change: Change) {
        let ms = ms.max(self.events.last().map_or(0, |e| e.ms));
        self.events.push(Event { ms, page, change });
    }
    pub fn finish(&mut self, ms: u64) {
        self.duration_ms = ms;
        for e in &mut self.events {
            e.ms = e.ms.min(ms);
        }
    }
}

#[derive(Serialize)]
pub struct RecordingInfo {
    pub duration_ms: u64,
    pub viewport: [u32; 2],
    pub video: &'static str,
    pub timeline: &'static str,
}

#[derive(Serialize)]
pub struct Review<'a> {
    pub schema: u32,
    pub source_file: &'a str,
    pub source_name: &'a str,
    pub source_sha256: &'a str,
    pub units: &'a str,
    pub sheets: &'a [Sheet],
    pub final_state: &'a Board,
    pub recording: Option<RecordingInfo>,
}

impl<'a> Review<'a> {
    pub fn new(
        plan: &'a Plan,
        name: &'a str,
        board: &'a Board,
        recording: Option<&Timeline>,
    ) -> Self {
        Self {
            schema: 2,
            source_file: plan.source_name(),
            source_name: name,
            source_sha256: &plan.hash,
            units: if plan.is_pdf() {
                "displayed PDF points"
            } else {
                "SVG CSS pixels"
            },
            sheets: &plan.sheets,
            final_state: board,
            recording: recording.map(|t| RecordingInfo {
                duration_ms: t.duration_ms,
                viewport: t.viewport,
                video: "review.mp4",
                timeline: "timeline.json",
            }),
        }
    }
}

// A mutation and its exact inverse. The timeline records the actual changes, so replay
// can undo marks already present at the start without the user's previous edit history.
type Edit = Vec<(Change, Change)>;

#[derive(Default)]
pub struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    removals: Edit,
}

impl History {
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn push(&mut self, edit: Edit) {
        if !edit.is_empty() {
            self.redo.clear();
            self.undo.push(edit);
        }
    }
    pub fn added(&mut self, index: usize, mark: Mark) {
        self.push(vec![(
            Change::Remove { id: mark.id },
            Change::Put { mark, index },
        )]);
    }
    pub fn replaced(&mut self, before: Mark, after: Mark) {
        self.push(vec![(Change::Replace(before), Change::Replace(after))]);
    }
    pub fn removed(&mut self, index: usize, mark: Mark) {
        let id = mark.id;
        self.removals
            .push((Change::Put { index, mark }, Change::Remove { id }));
    }
    pub fn finish_removals(&mut self, cancel: bool) -> Vec<Change> {
        let edit = std::mem::take(&mut self.removals);
        if cancel {
            return edit.into_iter().rev().map(|(undo, _)| undo).collect();
        }
        self.push(edit);
        Vec::new()
    }
    pub fn note(&mut self, id: u64, before: String, after: String) {
        self.push(vec![(
            Change::EditNote { id, text: before },
            Change::EditNote { id, text: after },
        )]);
    }
    pub fn step(&mut self, forward: bool) -> Vec<Change> {
        let (from, to) = if forward {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let Some(edit) = from.pop() else {
            return Vec::new();
        };
        // Restore the last removed item first so each insertion index is valid.
        let changes = if forward {
            edit.iter().map(|(_, redo)| redo.clone()).collect()
        } else {
            edit.iter().rev().map(|(undo, _)| undo.clone()).collect()
        };
        to.push(edit);
        changes
    }
}
