//! A camera is relative to one sheet. Crossing a seam changes the reference
//! sheet without moving the stack. The same layout drives input, ink and replay.
use crate::{
    Gesture, Point, Projection, State,
    document::Sheet,
    review::{Board, Change},
    view::View,
};

#[derive(Clone, Copy, PartialEq)]
pub struct Location {
    page: usize,
    view: View,
}

#[derive(Default)]
pub struct Navigation {
    back: Vec<Location>,
    forward: Vec<Location>,
    previous: Option<usize>,
    wheel: Option<(f64, bool)>,
}

impl Projection {
    fn view(self) -> View {
        View {
            center: self.sheet(self.area.map(|v| v * 0.5)),
            zoom: self.zoom,
        }
    }
    fn gap(self) -> f32 {
        self.area[1] * 0.025
    }
    fn adjacent(self, paper: Point, below: bool) -> Self {
        let mut other = View {
            zoom: self.zoom,
            ..View::fit(paper)
        }
        .project(paper, self.area);
        other.offset[0] =
            self.offset[0] + (self.paper[0] * self.scale - paper[0] * other.scale) * 0.5;
        other.offset[1] = if below {
            self.offset[1] + self.paper[1] * self.scale + self.gap()
        } else {
            self.offset[1] - paper[1] * other.scale - self.gap()
        };
        other
    }
}

impl Board {
    pub fn visible(&self, sheets: &[Sheet], area: Point) -> Vec<(usize, Projection)> {
        let i = self.index();
        let current = self.page().view.project(sheets[i].size, area);
        let mut pages = vec![(i, current)];
        if !self.single_page {
            let mut p = current;
            for j in (0..i).rev() {
                if p.offset[1] <= p.gap() {
                    break;
                }
                p = p.adjacent(sheets[j].size, false);
                pages.push((j, p));
            }
            p = current;
            for (j, sheet) in sheets.iter().enumerate().skip(i + 1) {
                if p.offset[1] + p.paper[1] * p.scale + p.gap() >= area[1] {
                    break;
                }
                p = p.adjacent(sheet.size, true);
                pages.push((j, p));
            }
        }
        pages
    }
}

impl State {
    pub fn visible(&self) -> Vec<(usize, Projection)> {
        self.doc.board.visible(&self.doc.plan.sheets, self.area)
    }
    pub fn page_at(&self, at: Point) -> Option<(usize, Projection)> {
        self.visible()
            .into_iter()
            .find(|(_, p)| p.inside(p.sheet(at)))
    }
    pub fn location(&self) -> Location {
        Location {
            page: self.page(),
            view: self.doc.board.page().view,
        }
    }
    pub fn remember(&mut self, from: Location) {
        self.navigation.wheel = None;
        if from != self.location() {
            self.navigation.back.push(from);
            self.navigation.forward.clear();
        }
    }
    pub fn restore(&mut self, location: Location) {
        if self.page() != location.page {
            self.navigation.previous = Some(self.page());
            self.pending_scroll = true;
            self.selected = None;
        }
        self.hover_note = None;
        if self.location() != location {
            self.apply(location.page, Change::View(location.view));
        }
    }
    pub fn navigate(&mut self, forward: bool) {
        let now = self.location();
        let nav = &mut self.navigation;
        let (from, to) = if forward {
            (&mut nav.forward, &mut nav.back)
        } else {
            (&mut nav.back, &mut nav.forward)
        };
        if let Some(location) = from.pop() {
            to.push(now);
            nav.wheel = None;
            self.restore(location);
        }
    }
    pub fn previous(&mut self, matched: bool) {
        if let Some(page) = self.navigation.previous {
            self.switch_page(page, matched);
        }
    }
    pub fn visit(&mut self, page: usize) {
        self.switch_page(page, false);
    }
    pub fn switch_page(&mut self, page: usize, matched: bool) {
        if self.gesture != Gesture::None || !(1..=self.doc.plan.sheets.len()).contains(&page) {
            return;
        }
        let from = self.location();
        if page != from.page {
            let view = if matched {
                let size = self.doc.plan.sheets[page - 1].size;
                let paper = self.paper();
                View {
                    center: std::array::from_fn(|i| from.view.center[i] / paper[i] * size[i]),
                    ..from.view
                }
            } else {
                self.doc.board.layers[page - 1].view
            };
            self.restore(Location { page, view });
            self.remember(from);
        }
        self.pending_scroll = true;
    }
    pub fn focus_view(&mut self, page: usize, view: View) {
        let from = self.location();
        self.restore(Location { page, view });
        self.remember(from);
    }
    pub fn fit(&mut self) {
        if self.gesture == Gesture::None {
            self.focus_view(self.page(), View::fit(self.paper()));
        }
    }
    pub fn toggle_layout(&mut self) {
        if self.gesture != Gesture::None {
            return;
        }
        self.change(Change::SinglePage(!self.doc.board.single_page));
        self.hover_note = None;
        self.navigation.wheel = None;
        if self.doc.board.single_page {
            let p = self.projection();
            self.change(Change::View(self.location().view.bounded(p)));
        }
    }
    // Keep the sheet nearest the viewport center active while scrolling.
    fn camera(&mut self, mut i: usize, view: View, scroll: bool) {
        let sheets = &self.doc.plan.sheets;
        let mut p = view.project(sheets[i].size, self.area);
        if !self.doc.board.single_page {
            let mid = self.area[1] * 0.5;
            while i > 0 && p.offset[1] > mid + p.gap() * 0.5 {
                i -= 1;
                p = p.adjacent(sheets[i].size, false);
            }
            while i + 1 < sheets.len() && p.offset[1] + p.paper[1] * p.scale < mid - p.gap() * 0.5 {
                i += 1;
                p = p.adjacent(sheets[i].size, true);
            }
        }
        let mut view = p.view().bounded(p);
        if scroll {
            let half = (self.area[1] * 0.5 / p.scale).min(p.paper[1] * 0.5);
            if i == 0 {
                view.center[1] = view.center[1].max(half);
            }
            if i + 1 == sheets.len() {
                view.center[1] = view.center[1].min(p.paper[1] - half);
            }
        }
        self.restore(Location { page: i + 1, view });
    }
    pub fn activate(&mut self, i: usize, p: Projection) {
        if self.index() != i {
            self.restore(Location {
                page: i + 1,
                view: p.view(),
            });
        }
    }
    pub fn pan(&mut self, delta: Point, scroll: bool) {
        if delta == [0., 0.] {
            return;
        }
        let v = self
            .location()
            .view
            .pan(self.projection(), delta[0], delta[1]);
        self.camera(self.index(), v, scroll);
    }
    fn zoom_at(&mut self, at: Point, factor: f32) {
        let (i, p) = self
            .page_at(at)
            .unwrap_or((self.index(), self.projection()));
        let view = p.view().zoom_at(p, at, factor);
        if view.zoom != p.zoom {
            self.camera(i, view, false);
        }
    }
    pub fn wheel(&mut self, e: rune::WheelEvent) {
        if !matches!(self.gesture, Gesture::None | Gesture::Pan { .. }) || self.busy() {
            return;
        }
        let zoom = self.doc.board.single_page || e.mods.cmd || e.mods.ctrl;
        let from = self.location();
        if zoom {
            self.zoom_at([e.x, e.y], (e.dy * 0.004).exp());
        } else {
            self.pan([e.dx, e.dy], true);
        }
        if self.gesture == Gesture::None && from != self.location() {
            let time = e.time.unwrap_or_default();
            if !self.navigation.wheel.is_some_and(|(last, was_zoom)| {
                was_zoom == zoom && (0. ..0.35).contains(&(time - last))
            }) {
                self.remember(from);
            }
            self.navigation.wheel = Some((time, zoom));
        }
    }
    pub fn zoom_center(&mut self, factor: f32) {
        if self.gesture != Gesture::None {
            return;
        }
        let from = self.location();
        self.zoom_at(self.area.map(|v| v * 0.5), factor);
        self.remember(from);
    }
}
