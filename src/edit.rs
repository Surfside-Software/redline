use crate::{
    COLORS, Dialog, State, WIDTHS,
    document::Point,
    ink::{Mark, Tool, distance},
    review::Change,
    view::View,
};
use rune::{Key, KeyEvent, Phase, PointerButton, TextEdit, Tx};

#[derive(PartialEq, Copy, Clone)]
pub enum Gesture {
    None,
    Pan(View),
    Draw,
    Laser,
    Erase,
    Pin(Point),
}

impl State {
    pub fn select(&mut self, t: Tool) {
        if self.gesture != Gesture::None {
            return;
        }
        if self.tool == Tool::Highlight && self.color == 2 {
            self.color = 0;
        }
        if t == Tool::Highlight {
            self.color = 2;
        }
        if self.tool == Tool::Pointer && self.doc.board.cursor.is_some() {
            self.change(Change::HidePointer);
        }
        self.tool = t;
    }

    pub fn undo(&mut self, forward: bool) {
        if self.gesture == Gesture::None
            && let Some(c) = self.history().step(forward)
        {
            self.change(c);
            self.save();
        }
    }

    pub fn remove(&mut self, id: u64) {
        if let Some((i, m)) = self
            .doc
            .board
            .page()
            .marks
            .iter()
            .enumerate()
            .find(|(_, m)| m.id == id)
        {
            let mark = m.clone();
            self.history().removed(i, mark);
            self.change(Change::Remove { id });
        }
    }

    fn erase_at(&mut self, p: Point) {
        let projection = self.projection();
        if let Some(m) = self
            .doc
            .board
            .page()
            .marks
            .iter()
            .rev()
            .find(|m| m.hit(p, 6., projection))
        {
            self.remove(m.id);
        }
    }

    pub fn clear(&mut self) {
        while let Some(m) = self.doc.board.page().marks.last() {
            self.remove(m.id);
        }
        self.save();
        self.dismiss();
    }

    pub fn fit(&mut self) {
        if self.gesture == Gesture::None {
            self.change(Change::View(View::fit(self.paper())));
        }
    }

    pub fn zoom(&mut self, at: Point, factor: f32) {
        if self.gesture != Gesture::None {
            return;
        }
        let v = self.doc.board.page().view;
        let new = v.zoom_at(self.projection(), at, factor);
        if v != new {
            self.change(Change::View(new));
        }
    }

    pub fn zoom_center(&mut self, factor: f32) {
        self.zoom(self.area.map(|v| v * 0.5), factor);
    }

    pub fn locate(&mut self, page: usize, id: u64) {
        self.visit(page);
        if let Some(m) = self.doc.board.page().marks.iter().find(|m| m.id == id) {
            let [x0, y0, x1, y1] = m.bounds();
            let size = self.paper();
            let scale = View::fit(size).project(size, self.area).scale;
            let zoom = (self.area[0] / (x1 - x0).max(m.width * 24.))
                .min(self.area[1] / (y1 - y0).max(m.width * 24.))
                * 0.48
                / scale;
            self.change(Change::View(View {
                center: [(x0 + x1) * 0.5, (y0 + y1) * 0.5],
                zoom: zoom.clamp(1., 12.),
            }));
        }
    }

    fn make_mark(&self, p: Point) -> Mark {
        let projection = self.projection();
        let width = match self.tool {
            Tool::Note => 2.35,
            Tool::Highlight => WIDTHS[self.width] * 6.,
            _ => WIDTHS[self.width],
        } / projection.scale;
        Mark {
            id: self.doc.next_id,
            tool: self.tool,
            rgb: COLORS[self.color],
            width,
            cloud_zoom: (self.tool == Tool::Cloud).then_some(projection.zoom),
            points: vec![p],
            note: String::new(),
        }
    }

    pub fn note(&mut self, mark: Mark, tx: &mut Tx) {
        self.input = TextEdit::new(mark.note.clone());
        self.dialog = Dialog::Note(mark);
        tx.focus("note-input", false);
    }

    pub fn submit_note(&mut self) {
        let Dialog::Note(mut mark) = self.dialog.clone() else {
            return;
        };
        let text = self.input.text.trim().to_string();
        if text.is_empty() && (mark.tool == Tool::Note || mark.note.is_empty()) {
            return;
        }
        let id = mark.id;
        if id == self.doc.next_id {
            self.doc.next_id += 1;
            mark.note = text;
            let index = self.doc.board.page().marks.len();
            self.history().added(index, mark.clone());
            self.change(Change::Put { index, mark });
        } else if mark.note != text {
            self.history().note(id, mark.note, text.clone());
            self.change(Change::EditNote { id, text });
        }
        self.dismiss();
        self.save();
    }

    pub fn jump(&mut self, tx: &mut Tx) {
        self.input = TextEdit::default();
        self.dialog = Dialog::Jump(0);
        tx.focus("page-input", false);
    }

    pub fn sheet_matches(&self) -> Vec<usize> {
        let value = self.input.text.trim().to_lowercase();
        if value.is_empty() {
            return vec![];
        }
        let number = value.parse::<usize>().ok();
        let simple = value.replace(['-', '.', ' '], "");
        let mut matches = vec![];
        for sheet in &self.doc.plan.sheets {
            let label = sheet.label.to_lowercase();
            let title = sheet.title.as_deref().unwrap_or_default().to_lowercase();
            let code = label.replace(['-', '.', ' '], "");
            let rank = if number == Some(sheet.number) {
                0
            } else if label == value || (!simple.is_empty() && code == simple) {
                1
            } else if number.is_some() {
                continue;
            } else if title == value {
                2
            } else if !simple.is_empty() && code.starts_with(&simple) {
                3
            } else if title.starts_with(&value) {
                4
            } else if title.contains(&value) || label.contains(&value) {
                5
            } else {
                continue;
            };
            matches.push((rank, sheet.number));
        }
        matches.sort_unstable();
        matches.into_iter().map(|(_, page)| page).collect()
    }

    pub fn submit_jump(&mut self) {
        if let Dialog::Jump(pos) = self.dialog
            && let Some(page) = self.sheet_matches().get(pos)
        {
            let page = *page;
            self.dismiss();
            self.visit(page);
        }
    }

    pub fn pointer(&mut self, p: Point) {
        if (self.session.is_some() || self.tool == Tool::Pointer) && self.gesture == Gesture::None {
            let proj = self.projection();
            let at = proj.sheet(p);
            if proj.inside(at) {
                if self.doc.board.cursor != Some(at) {
                    self.change(Change::Pointer(at));
                }
            } else {
                self.leave();
            }
        }
    }

    pub fn leave(&mut self) {
        if self.doc.board.cursor.is_some() {
            self.change(Change::HidePointer);
        }
    }

    pub fn drag(&mut self, d: &rune::Drag, tx: &mut Tx) {
        if self.busy() {
            return;
        }
        let projection = self.projection();
        let point = projection.sheet([d.x, d.y]);
        let p = projection.clamp(point);
        if d.phase == Phase::Down {
            if tx.button() == PointerButton::Secondary || self.tool == Tool::Pan {
                self.gesture = Gesture::Pan(self.doc.board.page().view);
                return;
            }
            if !projection.inside(point) {
                return;
            }
            self.gesture = match self.tool {
                Tool::Pan => unreachable!(),
                Tool::Eraser => {
                    self.erase_at(p);
                    Gesture::Erase
                }
                Tool::Pointer => {
                    self.change(Change::Pointer(p));
                    Gesture::Laser
                }
                Tool::Note => Gesture::Pin(p),
                _ => {
                    let index = self.doc.board.page().marks.len();
                    let mark = self.make_mark(p);
                    self.doc.next_id += 1;
                    self.change(Change::Put { index, mark });
                    Gesture::Draw
                }
            };
            return;
        }
        let up = d.phase == Phase::Up;
        match self.gesture {
            Gesture::None => {}
            Gesture::Pan(start) => {
                let view = if d.cancelled() {
                    start
                } else {
                    start.pan(projection, d.dx, d.dy)
                };
                if view != self.doc.board.page().view {
                    self.change(Change::View(view));
                }
            }
            Gesture::Draw => {
                let mark = self.doc.board.page().marks.last().unwrap();
                let at = *mark.points.last().unwrap();
                if at != p && (up || distance(p, at) * projection.scale > 0.45) {
                    self.change(Change::Draw { at: p });
                }
                if up {
                    let index = self.doc.board.page().marks.len() - 1;
                    let mark = self.doc.board.page().marks[index].clone();
                    if d.cancelled()
                        || (!matches!(mark.tool, Tool::Pen | Tool::Highlight)
                            && distance(mark.points[0], p) * projection.scale < 2.)
                    {
                        self.change(Change::Remove { id: mark.id });
                    } else {
                        self.history().added(index, mark);
                        self.save();
                    }
                    self.leave();
                }
            }
            Gesture::Laser => {
                self.change(Change::Pointer(p));
            }
            Gesture::Erase => {
                if !d.cancelled() && !up {
                    self.erase_at(p);
                }
                if up {
                    self.save();
                }
            }
            Gesture::Pin(at) if up && !d.cancelled() => {
                let hit = self
                    .doc
                    .board
                    .page()
                    .marks
                    .iter()
                    .rev()
                    .find(|m| m.hit(at, 3., projection))
                    .cloned();
                self.note(hit.unwrap_or_else(|| self.make_mark(at)), tx);
            }
            Gesture::Pin(_) => {}
        }
        if up {
            self.gesture = Gesture::None;
        }
    }
}

pub fn on_key(s: &mut State, e: &KeyEvent, tx: &mut Tx) -> bool {
    if s.dialog != Dialog::None {
        if e.key == Key::Escape {
            s.dismiss();
            return true;
        }
        return false;
    }
    if s.busy() || s.gesture != Gesture::None {
        return false;
    }
    match &e.key {
        Key::Command('o') => s.open(tx),
        Key::Command('z') => s.undo(e.mods.shift),
        Key::Command('y') => s.undo(true),
        Key::Command('g') => s.jump(tx),
        Key::Command('s') | Key::Command('e') => s.package(),
        Key::Command('r') => s.toggle(),
        Key::Command('0') => s.fit(),
        Key::Command('+') | Key::Command('=') => s.zoom_center(1.25),
        Key::Command('-') => s.zoom_center(0.8),
        Key::Right | Key::PageDown => s.visit(s.page() + 1),
        Key::Left | Key::PageUp => s.visit(s.page() - 1),
        Key::Home => s.visit(1),
        Key::End => s.visit(s.doc.plan.sheets.len()),
        Key::Escape => s.select(Tool::Pan),
        Key::Text(t) => match t.to_ascii_uppercase().as_str() {
            "F" | "0" => s.fit(),
            "B" => {
                s.sidebar = !s.sidebar;
                s.pending_scroll = true;
            }
            "+" | "=" => s.zoom_center(1.25),
            "-" => s.zoom_center(0.8),
            "?" => s.dialog = Dialog::Help,
            " " if s.session.is_some() => s.pause(),
            key => {
                if let Some(t) = Tool::ALL.into_iter().find(|t| t.key() == key) {
                    s.select(t);
                } else {
                    return false;
                }
            }
        },
        _ => return false,
    }
    true
}
