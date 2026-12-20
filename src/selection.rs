use crate::{Gesture, Mark, Point, Projection, State, Tool, ink::distance, review::Change};

#[derive(PartialEq)]
pub struct Transform {
    original: Mark,
    pub preview: Mark,
    handle: Option<usize>,
    copy: bool,
}

pub fn handles(m: &Mark) -> Vec<Point> {
    if m.points.len() < 2 {
        return vec![];
    }
    if m.tool == Tool::MLeader {
        return m.points.clone();
    }
    if m.tool == Tool::Arrow {
        return vec![m.points[0], m.points[m.points.len() - 1]];
    }
    let [x, y, r, b] = m.bounds();
    vec![[x, y], [r, y], [r, b], [x, b]]
}

pub fn constrain(tool: Tool, start: Point, end: Point, p: Projection) -> Point {
    let [x, y] = start;
    let dx = end[0] - x;
    let dy = end[1] - y;
    let delta = if matches!(tool, Tool::Box | Tool::Oval | Tool::Cloud) {
        let side = dx.abs().max(dy.abs());
        [side * dx.signum(), side * dy.signum()]
    } else {
        // tan(22.5°) splits each axis from the neighbouring diagonal.
        let threshold = std::f32::consts::SQRT_2 - 1.;
        if dy.abs() < dx.abs() * threshold {
            [dx, 0.]
        } else if dx.abs() < dy.abs() * threshold {
            [0., dy]
        } else {
            let side = (dx.abs() + dy.abs()) * 0.5;
            [dx.signum() * side, dy.signum() * side]
        }
    };
    let mut factor = 1_f32;
    for i in 0..2 {
        if delta[i] > 0. {
            factor = factor.min((p.paper[i] - start[i]) / delta[i]);
        }
        if delta[i] < 0. {
            factor = factor.min(-start[i] / delta[i]);
        }
    }
    p.clamp([x + factor * delta[0], y + factor * delta[1]])
}

impl Transform {
    pub fn update(&mut self, delta: Point, p: Projection, shift: bool) {
        let m = &self.original;
        if delta == [0., 0.] {
            self.preview.points.clone_from(&m.points);
            return;
        }
        let [x, y, r, b] = m.bounds();
        let Some(handle) = self.handle else {
            let dx = delta[0].clamp(-x, p.paper[0] - r);
            let dy = delta[1].clamp(-y, p.paper[1] - b);
            for (v, src) in self.preview.points.iter_mut().zip(&m.points) {
                *v = p.clamp([src[0] + dx, src[1] + dy]);
            }
            return;
        };
        let corners = handles(m);
        let a = corners[handle];
        if m.tool == Tool::MLeader {
            self.preview.points[handle] = p.clamp([a[0] + delta[0], a[1] + delta[1]]);
            return;
        }
        let arrow = m.tool == Tool::Arrow;
        let anchor = if arrow {
            corners[1 - handle]
        } else {
            corners[(handle + 2) % 4]
        };
        let mut target = p.clamp([a[0] + delta[0], a[1] + delta[1]]);
        if shift && matches!(m.tool, Tool::Arrow | Tool::Box | Tool::Oval | Tool::Cloud) {
            target = constrain(m.tool, anchor, target, p);
        }
        if arrow {
            let endpoint = if handle == 0 { 0 } else { m.points.len() - 1 };
            self.preview.points[endpoint] = target;
        } else {
            for (v, src) in self.preview.points.iter_mut().zip(&m.points) {
                *v = p.clamp(std::array::from_fn(|i| {
                    let span = a[i] - anchor[i];
                    if span == 0. {
                        src[i]
                    } else {
                        anchor[i] + (src[i] - anchor[i]) / span * (target[i] - anchor[i])
                    }
                }));
            }
        }
    }
}

impl State {
    pub fn start_edit(&mut self, point: Point, copy: bool) {
        let p = self.projection();
        let marks = &self.doc.board.page().marks;
        let handle = self
            .selected
            .and_then(|id| marks.iter().find(|m| m.id == id))
            .and_then(|m| {
                handles(m)
                    .iter()
                    .position(|pt| distance(*pt, point) * p.scale <= 8.)
                    .map(|h| (m, Some(h)))
            });
        let hit = handle.or_else(|| {
            marks
                .iter()
                .rev()
                .find(|m| m.hit(point, 5., p))
                .map(|m| (m, None))
        });
        self.selected = hit.map(|(m, _)| m.id);
        if let Some((m, h)) = hit {
            let mut preview = m.clone();
            if copy {
                preview.id = self.doc.next_id;
            }
            self.gesture = Gesture::Edit(Box::new(Transform {
                original: m.clone(),
                preview,
                handle: if copy { None } else { h },
                copy,
            }));
        }
    }

    pub fn finish_edit(&mut self, edit: Transform) {
        let Transform {
            original,
            preview,
            copy,
            ..
        } = edit;
        if original.points == preview.points {
            return;
        }
        if copy {
            self.doc.next_id += 1;
            let index = self.doc.board.page().marks.len();
            self.selected = Some(preview.id);
            self.history().added(index, preview.clone());
            self.change(Change::Put {
                index,
                mark: preview,
            });
        } else {
            self.history().replaced(original, preview.clone());
            self.change(Change::Replace(preview));
        }
        self.save();
    }
}
