use crate::{
    COLORS, Dialog, State, WIDTHS,
    document::Point,
    ink::{Mark, Tool, distance},
    review::Change,
    view::View,
};
use rune::{Key, KeyEvent, Phase, PointerButton, TextEdit, Tx};

#[derive(PartialEq)]
pub enum Gesture {
    None,
    Pan {
        start: crate::navigation::Location,
        last: Point,
    },
    Edit(Box<crate::selection::Transform>),
    Draw,
    Laser,
    Erase,
    Leader(Mark),
}

impl State {
    pub fn select(&mut self, t: Tool) {
        if self.gesture != Gesture::None {
            return;
        }
        self.styles[self.tool as usize] = (self.color, self.width);
        (self.color, self.width) = self.styles[t as usize];
        self.selected = None;
        self.hover_note = None;
        if self.tool == Tool::Pointer && self.doc.board.cursor.is_some() {
            self.change(Change::HidePointer);
        }
        self.tool = t;
    }

    pub fn undo(&mut self, forward: bool) {
        if self.gesture != Gesture::None {
            return;
        }
        let changes = self.history().step(forward);
        if !changes.is_empty() {
            self.selected = None;
            self.hover_note = None;
            for change in changes {
                self.change(change);
            }
            self.save();
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.remove_one(id);
        self.finish_erase(false);
    }
    fn finish_erase(&mut self, cancel: bool) {
        for undo in self.history().finish_removals(cancel) {
            self.change(undo);
        }
        if !cancel {
            self.save();
        }
    }
    fn remove_one(&mut self, id: u64) {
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
            if self.selected == Some(id) {
                self.selected = None;
            }
            self.hover_note = None;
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
            self.remove_one(m.id);
        }
    }

    pub fn clear(&mut self) {
        while let Some(m) = self.doc.board.page().marks.last() {
            self.remove_one(m.id);
        }
        self.finish_erase(false);
        self.dismiss();
    }

    pub fn locate(&mut self, page: usize, id: u64) {
        if let Some(m) = self.doc.board.layers[page - 1]
            .marks
            .iter()
            .find(|m| m.id == id)
        {
            let [x0, y0, x1, y1] = m.bounds();
            let size = self.doc.plan.sheets[page - 1].size;
            let scale = View::fit(size).project(size, self.area).scale;
            let zoom = (self.area[0] / (x1 - x0).max(m.width * 24.))
                .min(self.area[1] / (y1 - y0).max(m.width * 24.))
                * 0.48
                / scale;
            self.focus_view(
                page,
                View {
                    center: [(x0 + x1) * 0.5, (y0 + y1) * 0.5],
                    zoom: zoom.clamp(1., 12.),
                },
            );
        }
    }

    fn make_mark(&self, p: Point) -> Mark {
        let projection = self.projection();
        let width = match self.tool {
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
        let text = self.input.text.trim().to_string();
        if text.is_empty()
            && matches!(&self.dialog, Dialog::Note(m) if m.tool == Tool::MLeader || m.note.is_empty())
        {
            return;
        }
        let Dialog::Note(mut mark) = std::mem::take(&mut self.dialog) else {
            return;
        };
        let id = mark.id;
        if mark.tool == Tool::MLeader {
            self.selected = Some(id);
        }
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

    pub fn submit_jump(&mut self, matched: bool) {
        if let Dialog::Jump(pos) = self.dialog
            && let Some(page) = self.sheet_matches().get(pos)
        {
            let page = *page;
            self.dismiss();
            self.switch_page(page, matched);
        }
    }

    pub fn pointer(&mut self, p: Point) {
        if self.gesture != Gesture::None {
            return;
        }
        let Some((i, proj)) = self.page_at(p) else {
            self.leave();
            return;
        };
        self.hover_note = if self.doc.board.hidden {
            None
        } else {
            self.doc.board.layers[i]
                .marks
                .iter()
                .rev()
                .find(|m| !m.note.is_empty() && m.hit(proj.sheet(p), 4., proj))
                .map(|m| (m.id, p))
        };
        if self.session.is_some() || self.tool == Tool::Pointer {
            let at = self.projection().sheet(p);
            if self.doc.board.cursor != Some(at) {
                self.change(Change::Pointer(at));
            }
        }
    }

    pub fn leave(&mut self) {
        self.hover_note = None;
        if self.doc.board.cursor.is_some() {
            self.change(Change::HidePointer);
        }
    }

    pub fn drag(&mut self, d: &rune::Drag, tx: &mut Tx) {
        if self.busy() {
            return;
        }
        if d.phase == Phase::Down {
            self.leave();
            if tx.button() == PointerButton::Middle && d.clicks == 2 {
                self.fit();
                return;
            }
            let mods = d.press_mods();
            if tx.button() != PointerButton::Primary
                || self.space_pan
                || (self.tool == Tool::Pan && !mods.alt && !mods.cmd && !mods.ctrl)
            {
                self.gesture = Gesture::Pan {
                    start: self.location(),
                    last: [0.; 2],
                };
                return;
            }
            if self.doc.board.hidden {
                return;
            }
            let Some((i, proj)) = self.page_at([d.x, d.y]) else {
                self.selected = None;
                return;
            };
            self.activate(i, proj);
            let p = proj.sheet([d.x, d.y]);
            let copy = mods.cmd || mods.ctrl;
            if mods.alt || (self.tool == Tool::Eraser && !copy) {
                self.erase_at(p);
                self.gesture = Gesture::Erase;
                return;
            }
            if copy || self.tool == Tool::Select {
                self.start_edit(p, copy);
                return;
            }
            if self.tool == Tool::MLeader
                && mods.shift
                && let Some(mark) = self
                    .doc
                    .board
                    .page()
                    .marks
                    .iter()
                    .find(|m| Some(m.id) == self.selected && m.tool == Tool::MLeader)
            {
                let mut updated = mark.clone();
                updated.points.push(p);
                let original = mark.clone();
                self.history().replaced(original, updated.clone());
                self.change(Change::Replace(updated));
                self.save();
                return;
            }
            self.selected = None;
            self.gesture = match self.tool {
                Tool::Pan | Tool::Eraser | Tool::Select => unreachable!(),
                Tool::Pointer => {
                    self.change(Change::Pointer(p));
                    Gesture::Laser
                }
                Tool::MLeader => Gesture::Leader(self.make_mark(p)),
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
        let projection = self.projection();
        let p = projection.clamp(projection.sheet([d.x, d.y]));
        let shift = tx.mods().shift;
        match &mut self.gesture {
            Gesture::None => {}
            Gesture::Pan { start, last } => {
                let start = *start;
                let delta = [d.dx - last[0], d.dy - last[1]];
                *last = [d.dx, d.dy];
                if d.cancelled() {
                    self.restore(start);
                } else {
                    self.pan(delta, false);
                    if up {
                        self.remember(start);
                    }
                }
            }
            Gesture::Edit(edit) => {
                if !d.cancelled() {
                    edit.update(
                        [d.dx / projection.scale, d.dy / projection.scale],
                        projection,
                        shift,
                    );
                    if up
                        && let Gesture::Edit(edit) =
                            std::mem::replace(&mut self.gesture, Gesture::None)
                    {
                        self.finish_edit(*edit);
                    }
                }
            }
            Gesture::Draw => {
                let mark = self.doc.board.page().marks.last().unwrap();
                let p = if shift {
                    crate::selection::constrain(mark.tool, mark.points[0], p, projection)
                } else {
                    p
                };
                let at = *mark.points.last().unwrap();
                if at != p && (up || distance(p, at) * projection.scale > 0.45) {
                    self.change(Change::Draw {
                        at: p,
                        straight: shift,
                    });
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
                    self.finish_erase(d.cancelled());
                }
            }
            Gesture::Leader(mark) => {
                mark.extend(p);
                if up && !d.cancelled() {
                    let mut mark = mark.clone();
                    let at = mark.points[0];
                    if distance(at, p) * projection.scale < 3. {
                        if let Some(hit) = self
                            .doc
                            .board
                            .page()
                            .marks
                            .iter()
                            .rev()
                            .find(|m| m.hit(at, 3., projection))
                        {
                            mark = hit.clone();
                        } else {
                            mark.points.truncate(1);
                            mark.default_elbow(self.paper());
                        }
                    }
                    self.note(mark, tx);
                }
            }
        }
        if up {
            self.gesture = Gesture::None;
        }
    }
}

impl State {
    pub fn release_holds(&mut self) {
        self.space_pan = false;
        if self.doc.board.hidden {
            self.change(Change::HideMarks(false));
        }
    }
}

pub fn key_up(s: &mut State, e: &KeyEvent, _: &mut Tx) -> bool {
    if s.doc.0.is_none() {
        return false;
    }
    match &e.key {
        Key::Command(' ') if s.space_pan => s.space_pan = false,
        Key::Command('i') if s.doc.board.hidden => s.change(Change::HideMarks(false)),
        Key::Text(t) if t == " " && s.space_pan => s.space_pan = false,
        Key::Text(t) if t.eq_ignore_ascii_case("i") && s.doc.board.hidden => {
            s.change(Change::HideMarks(false))
        }
        _ => return false,
    }
    true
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
        _ if s.doc.0.is_none() => return false,
        Key::Command('z') => s.undo(e.mods.shift),
        Key::Command('y') => s.undo(true),
        Key::Command('g') => s.jump(tx),
        Key::Command('s') | Key::Command('e') => s.package(false),
        Key::Command('r') => s.toggle(),
        Key::Command('0') => s.fit(),
        Key::Command('+') | Key::Command('=') => s.zoom_center(1.25),
        Key::Command('-') => s.zoom_center(0.8),
        Key::Left | Key::Right if e.mods.alt => s.navigate(e.key == Key::Right),
        Key::Right | Key::PageDown => s.switch_page(s.page() + 1, e.mods.shift),
        Key::Left | Key::PageUp => s.switch_page(s.page() - 1, e.mods.shift),
        Key::Home => s.switch_page(1, e.mods.shift),
        Key::End => s.switch_page(s.doc.plan.sheets.len(), e.mods.shift),
        Key::Delete => {
            if let Some(id) = s.selected {
                s.remove(id);
            }
        }
        Key::Escape if s.selected.is_some() => s.selected = None,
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
            " " if s.session.is_some() => {
                if !tx.key_repeat() {
                    s.pause();
                }
            }
            " " => s.space_pan = true,
            "I" => {
                if !s.doc.board.hidden {
                    s.hover_note = None;
                    s.change(Change::HideMarks(true));
                }
            }
            "J" => {
                if !tx.key_repeat() {
                    s.toggle_layout();
                }
            }
            "Q" => {
                if !tx.key_repeat() {
                    s.previous(e.mods.shift);
                }
            }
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
