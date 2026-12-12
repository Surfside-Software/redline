use serde::{Deserialize, Serialize};

pub const W: u32 = 1280;
pub const H: u32 = 720;
pub type Point = [f32; 2];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub offset: Point,
    pub scale: f32,
}

impl View {
    pub fn fit([w, h]: Point) -> Self {
        let scale = (W as f32 / w).min(H as f32 / h);
        Self {
            offset: [(W as f32 - w * scale) / 2., (H as f32 - h * scale) / 2.],
            scale,
        }
    }
    pub fn screen(self, [x, y]: Point) -> Point {
        [
            x * self.scale + self.offset[0],
            y * self.scale + self.offset[1],
        ]
    }
    pub fn sheet(self, [x, y]: Point) -> Point {
        [
            (x - self.offset[0]) / self.scale,
            (y - self.offset[1]) / self.scale,
        ]
    }
    pub fn zoom(self, at: Point, scale: f32) -> Self {
        let [x, y] = self.sheet(at);
        Self {
            scale,
            offset: [at[0] - x * scale, at[1] - y * scale],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Page {
    pub view: View,
    pub strokes: Vec<Vec<Point>>,
    pub pointer: Option<Point>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Begin(Point),
    Ink(Point),
    Point(Point),
    View(View),
    Undo,
}

impl Page {
    pub fn new(size: Point) -> Self {
        Self {
            view: View::fit(size),
            strokes: vec![],
            pointer: None,
        }
    }
    pub fn apply(&mut self, change: Change) {
        match change {
            Change::Begin(p) => {
                self.strokes.push(vec![p]);
                self.pointer = Some(p);
            }
            Change::Ink(p) => {
                if let Some(current) = self.strokes.last_mut() {
                    current.push(p);
                }
                self.pointer = Some(p);
            }
            Change::Point(p) => self.pointer = Some(p),
            Change::View(view) => {
                self.view = view;
                self.pointer = None;
            }
            Change::Undo => {
                self.strokes.pop();
            }
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Event {
    pub ms: u64,
    pub change: Change,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Review {
    pub schema: u32,
    pub sheet_size: Point,
    pub viewport: [u32; 2],
    pub initial: Page,
    pub events: Vec<Event>,
    pub duration_ms: u64,
}

impl Review {
    pub fn new(sheet_size: Point, initial: Page) -> Self {
        Self {
            schema: 1,
            sheet_size,
            viewport: [W, H],
            initial,
            events: vec![],
            duration_ms: 0,
        }
    }
    pub fn record(&mut self, ms: u64, change: Change) {
        self.events.push(Event { ms, change });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_keeps_the_target_fixed_on_portrait_paper() {
        let v = View::fit([600., 900.]);
        let target = [232., 580.];
        let cursor = v.screen(target);
        let zoomed = v.zoom(cursor, 2.5);
        for (a, b) in zoomed.sheet(cursor).into_iter().zip(target) {
            assert!((a - b).abs() < 0.001);
        }
    }

    #[test]
    fn replay_preserves_the_original_marks_and_corrections() {
        let mut initial = Page::new([600., 900.]);
        initial.apply(Change::Begin([10., 20.]));
        let mut review = Review::new([600., 900.], initial);
        review.record(30, Change::Begin([50., 55.]));
        review.record(40, Change::Ink([60., 65.]));
        review.record(60, Change::Undo);
        let saved: Review = serde_json::from_str(&serde_json::to_string(&review).unwrap()).unwrap();
        let mut page = saved.initial;
        for event in saved.events {
            page.apply(event.change);
        }
        assert_eq!(page.strokes, vec![vec![[10., 20.]]]);
    }
}
