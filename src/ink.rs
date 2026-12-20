//! The same geometric paths feed the Rune canvas, PDF annotations and video.
use crate::{document::Point, view::Projection};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    Select,
    Pan,
    Pointer,
    #[default]
    Pen,
    Highlight,
    Arrow,
    Box,
    Oval,
    Cloud,
    #[serde(rename = "mleader", alias = "note")]
    MLeader,
    Eraser,
}
impl Tool {
    pub const ALL: [Self; 11] = [
        Self::Select,
        Self::Pan,
        Self::Pointer,
        Self::Pen,
        Self::Highlight,
        Self::Arrow,
        Self::Box,
        Self::Oval,
        Self::Cloud,
        Self::MLeader,
        Self::Eraser,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Pan => "Pan",
            Self::Pointer => "Laser",
            Self::Pen => "Pen",
            Self::Highlight => "Highlight",
            Self::Arrow => "Arrow",
            Self::Box => "Rectangle",
            Self::Oval => "Ellipse",
            Self::Cloud => "Revision cloud",
            Self::MLeader => "MLeader",
            Self::Eraser => "Eraser",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Select => "V",
            Self::Pan => "H",
            Self::Pointer => "L",
            Self::Pen => "P",
            Self::Highlight => "M",
            Self::Arrow => "A",
            Self::Box => "R",
            Self::Oval => "O",
            Self::Cloud => "C",
            Self::MLeader => "N",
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
    /// Zoom when this cloud was drawn. Older drafts predate adaptive scallops.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud_zoom: Option<f32>,
    pub points: Vec<Point>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

pub struct Geometry {
    pub width: f32,
    pub paths: Vec<Vec<Point>>,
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

    /// Without a viewport, return the complete ink at its drawing zoom for the PDF.
    pub fn geometry(&self, view: Option<Projection>) -> Geometry {
        let width = self.width;
        let a = self.points[0];
        let b = *self.points.last().unwrap();
        let [x0, y0] = [a[0].min(b[0]), a[1].min(b[1])];
        let [x1, y1] = [a[0].max(b[0]), a[1].max(b[1])];
        let paths = match self.tool {
            Tool::Box => vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]],
            Tool::Oval => vec![ellipse(
                [(x0 + x1) / 2., (y0 + y1) / 2.],
                [(x1 - x0) / 2., (y1 - y0) / 2.],
            )],
            Tool::Arrow => arrow(a, b, width).into(),
            Tool::Cloud => return self.cloud(view, [x0, y0, x1, y1]),
            Tool::MLeader if self.points.len() >= 2 => {
                let elbow = self.points[1];
                let mut paths = vec![vec![elbow, self.landing()]];
                for &tip in self.points[..1].iter().chain(&self.points[2..]) {
                    paths.extend(arrow(elbow, tip, width));
                }
                paths
            }
            _ if self.points.len() == 1 => vec![vec![a, [a[0] + self.width * 0.01, a[1]]]],
            _ => vec![self.points.clone()],
        };
        Geometry { width, paths }
    }

    fn cloud(&self, view: Option<Projection>, [x0, y0, x1, y1]: [f32; 4]) -> Geometry {
        let drawn = self.cloud_zoom.unwrap_or(1.);
        let detail = view.map_or(drawn, |p| p.zoom.max(drawn));
        // Beyond the drawing zoom, hold the line weight steady and add scallops.
        let magnification = detail / drawn;
        let width = self.width / magnification;
        // Taper from eight stroke widths at fit to a readable minimum of 4.5.
        let spacing = width * (8. / detail.max(1.).sqrt()).max(4.5);
        let arc: [Point; 10] = std::array::from_fn(|j| {
            let angle = PI * j as f32 / 10.;
            [0.5 - 0.5 * angle.cos(), 0.34 * angle.sin()]
        });
        let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
        let mut paths = Vec::new();
        let mut path = Vec::new();
        for edge in corners.windows(2) {
            let [x, y] = edge[0];
            let (dx, dy) = (edge[1][0] - x, edge[1][1] - y);
            let count = (dx.hypot(dy) / spacing)
                .ceil()
                .clamp(1., (512. * magnification).ceil());
            let (dx, dy) = (dx / count, dy / count);
            // At 64x a single edge can span thousands of scallops. Skip whole
            // arcs outside the viewport, keeping their phase fixed while panning.
            let clip = view.map(|p| {
                let pad = dx.hypot(dy) * p.scale + 8.;
                (p.sheet([-pad; 2]), p.sheet(p.area.map(|s| s + pad)))
            });
            for i in 0..count as usize {
                let start = [x + i as f32 * dx, y + i as f32 * dy];
                if clip.is_some_and(|(lo, hi)| (0..2).any(|k| start[k] < lo[k] || start[k] > hi[k]))
                {
                    if !path.is_empty() {
                        path.push(start);
                        paths.push(std::mem::take(&mut path));
                    }
                    continue;
                }
                for [along, bulge] in arc {
                    path.push([
                        start[0] + along * dx + bulge * dy,
                        start[1] + along * dy - bulge * dx,
                    ]);
                }
            }
        }
        if !path.is_empty() {
            path.push(corners[0]);
            paths.push(path);
        }
        Geometry { width, paths }
    }

    pub fn hit(&self, p: Point, pixels: f32, view: Projection) -> bool {
        let tolerance = pixels / view.scale;
        if self.tool == Tool::MLeader && self.hit_text(p, tolerance) {
            return true;
        }
        let touches = |path: &[Point], reach: f32| {
            path.windows(2).any(|s| {
                let (a, b) = (s[0], s[1]);
                let dx = b[0] - a[0];
                let dy = b[1] - a[1];
                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy)
                    / (dx * dx + dy * dy).max(f32::EPSILON))
                .clamp(0., 1.);
                (a[0] + dx * t - p[0]).powi(2) + (a[1] + dy * t - p[1]).powi(2) <= reach * reach
            })
        };
        if matches!(self.tool, Tool::Pen | Tool::Highlight) && self.points.len() > 1 {
            return touches(&self.points, self.width * 0.5 + tolerance);
        }
        let ink = self.geometry(Some(view));
        ink.paths
            .iter()
            .any(|path| touches(path, ink.width * 0.5 + tolerance))
    }
}

fn arrow(a: Point, b: Point, width: f32) -> [Vec<Point>; 2] {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let scale = (5. * width / dx.hypot(dy).max(f32::EPSILON)).min(0.45);
    let wing = |sign: f32| {
        [
            b[0] - scale * (dx + sign * 0.55 * dy),
            b[1] - scale * (dy - sign * 0.55 * dx),
        ]
    };
    [vec![a, b], vec![wing(-1.), b, wing(1.)]]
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
