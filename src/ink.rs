//! The same geometric paths feed the Rune canvas, PDF annotations and video.
use crate::document::Point;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    Pan,
    Pointer,
    #[default]
    Pen,
    Highlight,
    Arrow,
    Box,
    Oval,
    Cloud,
    Note,
    Eraser,
}
impl Tool {
    pub const ALL: [Self; 10] = [
        Self::Pan,
        Self::Pointer,
        Self::Pen,
        Self::Highlight,
        Self::Arrow,
        Self::Box,
        Self::Oval,
        Self::Cloud,
        Self::Note,
        Self::Eraser,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Pan => "Pan",
            Self::Pointer => "Laser",
            Self::Pen => "Pen",
            Self::Highlight => "Highlight",
            Self::Arrow => "Arrow",
            Self::Box => "Rectangle",
            Self::Oval => "Ellipse",
            Self::Cloud => "Revision cloud",
            Self::Note => "Note",
            Self::Eraser => "Eraser",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Pan => "H",
            Self::Pointer => "L",
            Self::Pen => "P",
            Self::Highlight => "M",
            Self::Arrow => "A",
            Self::Box => "R",
            Self::Oval => "O",
            Self::Cloud => "C",
            Self::Note => "N",
            Self::Eraser => "E",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Mark {
    pub id: u64,
    pub tool: Tool,
    pub rgb: [u8; 3],
    pub width: f32,
    pub points: Vec<Point>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

impl Mark {
    pub fn extend(&mut self, p: Point) {
        match self.tool {
            Tool::Pen | Tool::Highlight => {
                if self.points.last() != Some(&p) {
                    self.points.push(p);
                }
            }
            _ => {
                self.points.truncate(1);
                self.points.push(p);
            }
        }
    }
    pub fn alpha(&self) -> u8 {
        if self.tool == Tool::Highlight {
            92
        } else {
            255
        }
    }
    pub fn bounds(&self) -> [f32; 4] {
        let mut min = self.points[0];
        let mut max = min;
        for point in &self.points {
            for i in 0..2 {
                min[i] = min[i].min(point[i]);
                max[i] = max[i].max(point[i]);
            }
        }
        [min[0], min[1], max[0], max[1]]
    }
    pub fn paths(&self) -> Vec<Vec<Point>> {
        let a = self.points[0];
        let b = *self.points.last().unwrap();
        let [x0, y0, x1, y1] = self.bounds();
        match self.tool {
            Tool::Box => vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]],
            Tool::Oval => vec![ellipse(
                [(x0 + x1) / 2., (y0 + y1) / 2.],
                [(x1 - x0) / 2., (y1 - y0) / 2.],
            )],
            Tool::Arrow => {
                let dx = b[0] - a[0];
                let dy = b[1] - a[1];
                let length = dx.hypot(dy);
                if length < f32::EPSILON {
                    return vec![vec![a, b]];
                }
                let scale = (5. * self.width / length).min(0.45);
                let wing = |sign: f32| {
                    [
                        b[0] - scale * (dx + sign * 0.55 * dy),
                        b[1] - scale * (dy - sign * 0.55 * dx),
                    ]
                };
                vec![vec![a, b], vec![wing(-1.), b, wing(1.)]]
            }
            Tool::Cloud => {
                let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
                let mut pts = Vec::new();
                for edge in corners.windows(2) {
                    let [x, y] = edge[0];
                    let (dx, dy) = (edge[1][0] - x, edge[1][1] - y);
                    let count = (dx.hypot(dy) / (self.width * 8.)).round().clamp(1., 60.) as usize;
                    for i in 0..count {
                        for j in 0..10 {
                            let angle = PI * (j as f32 / 10.);
                            let along = (i as f32 + 0.5 - 0.5 * angle.cos()) / count as f32;
                            let bulge = 0.34 * angle.sin() / count as f32;
                            pts.push([x + along * dx + bulge * dy, y + along * dy - bulge * dx]);
                        }
                    }
                }
                pts.push(corners[0]);
                vec![pts]
            }
            Tool::Note => {
                // A numbered pin. Its text travels in the PDF comment and the package index.
                let digits = self.id.to_string();
                let u = self.width;
                let radius = u * (5.8 + (digits.len() - 1) as f32 * 2.1);
                let mut paths = vec![ellipse(a, [radius, radius])];
                let segments = [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 0), (5, 2)];
                let masks = [63, 6, 91, 79, 102, 109, 125, 7, 127, 111];
                for (i, digit) in digits.bytes().enumerate() {
                    let mask = masks[(digit - b'0') as usize];
                    let x = a[0] + (i as f32 - (digits.len() - 1) as f32 / 2.) * 4.4 * u;
                    let grid = [
                        [-1.4, -2.7],
                        [1.4, -2.7],
                        [1.4, 0.],
                        [1.4, 2.7],
                        [-1.4, 2.7],
                        [-1.4, 0.],
                    ]
                    .map(|[dx, dy]| [x + dx * u, a[1] + dy * u]);
                    for (j, (a, b)) in segments.into_iter().enumerate() {
                        if mask & (1 << j) != 0 {
                            paths.push(vec![grid[a], grid[b]]);
                        }
                    }
                }
                paths
            }
            _ if self.points.len() == 1 => vec![vec![a, [a[0] + self.width * 0.01, a[1]]]],
            _ => vec![self.points.clone()],
        }
    }

    pub fn hit(&self, p: Point, tolerance: f32) -> bool {
        let reach = self.width * 0.5 + tolerance;
        if self.tool == Tool::Note && distance(self.points[0], p) < self.width * 6. + tolerance {
            return true;
        }
        self.paths().iter().any(|path| {
            path.windows(2).any(|s| {
                let (a, b) = (s[0], s[1]);
                let dx = b[0] - a[0];
                let dy = b[1] - a[1];
                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy)
                    / (dx * dx + dy * dy).max(f32::EPSILON))
                .clamp(0., 1.);
                distance([a[0] + dx * t, a[1] + dy * t], p) <= reach
            })
        })
    }
}

fn ellipse([x, y]: Point, [rx, ry]: Point) -> Vec<Point> {
    (0..=72)
        .map(|i| {
            let angle = i as f32 * TAU / 72.;
            [x + rx * angle.cos(), y + ry * angle.sin()]
        })
        .collect()
}

pub fn distance(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
