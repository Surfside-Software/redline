//! The same text contours go to Rune, PDF appearances and recording frames.
use crate::{Mark, Point, Tool};
use kurbo::{BezPath, PathEl};
use std::sync::OnceLock;
use ttf_parser::{Face, GlyphId, OutlineBuilder};

#[derive(Default)]
struct Outline(BezPath);

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((x as f64, -f64::from(y)));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((x as f64, -f64::from(y)));
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0
            .quad_to((a as f64, -f64::from(b)), (x as f64, -f64::from(y)));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.curve_to(
            (a as f64, -f64::from(b)),
            (c as f64, -f64::from(d)),
            (x as f64, -f64::from(y)),
        );
    }
    fn close(&mut self) {
        self.0.close_path();
    }
}

// Bounded by the glyph count in the embedded font. Never retain user strings.
fn glyph(font: &Face, id: GlyphId) -> &'static [Vec<Point>] {
    type Contours = Vec<Vec<Point>>;
    static CACHE: OnceLock<Vec<OnceLock<Contours>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| {
        (0..font.number_of_glyphs())
            .map(|_| OnceLock::new())
            .collect()
    });
    cache[id.0 as usize].get_or_init(|| {
        let mut outline = Outline::default();
        font.outline_glyph(id, &mut outline);
        let mut paths = vec![];
        kurbo::flatten(outline.0, 3., |el| match el {
            PathEl::MoveTo(p) => paths.push(vec![[p.x as f32, p.y as f32]]),
            PathEl::LineTo(p) => paths.last_mut().unwrap().push([p.x as f32, p.y as f32]),
            _ => {}
        });
        paths
    })
}

fn font() -> &'static Face<'static> {
    static FONT: OnceLock<Face<'static>> = OnceLock::new();
    FONT.get_or_init(|| {
        Face::parse(include_bytes!("../assets/LiberationSans-Bold.ttf"), 0).expect("embedded font")
    })
}

fn glyphs(line: &str, scale: f32) -> impl Iterator<Item = (GlyphId, f32)> + Clone {
    let font = font();
    line.chars().map(move |c| {
        let id = font.glyph_index(c).unwrap_or(GlyphId(0));
        (
            id,
            font.glyph_hor_advance(id).unwrap_or_default() as f32 * scale,
        )
    })
}

impl Mark {
    pub fn hit_text(&self, [px, py]: Point, tolerance: f32) -> bool {
        let [x, y] = self.landing();
        let u = (px - x) * (x - self.points[1][0]).signum();
        let em = self.width * 6.;
        let row = ((py - y) / em + 0.6) / 1.2;
        if u < -tolerance || row < 0. {
            return false;
        }
        self.note.lines().nth(row as usize).is_some_and(|line| {
            let scale = em / font().units_per_em() as f32;
            u <= self.width * 2. + tolerance + glyphs(line, scale).map(|(_, w)| w).sum::<f32>()
        })
    }

    // First point is the target, second is the common elbow, remaining points are targets.
    pub fn landing(&self) -> Point {
        let [x, y] = self.points[1];
        [x + (x - self.points[0][0]).signum() * 6. * self.width, y]
    }

    pub fn lettering(&self) -> Vec<Vec<Point>> {
        if self.tool != Tool::MLeader || self.note.is_empty() {
            return vec![];
        }
        let font = font();
        let em = self.width * 6.;
        let scale = em / font.units_per_em() as f32;
        let [x, mut y] = self.landing();
        y += em * 0.35;
        let right = x >= self.points[1][0];
        let mut paths = vec![];
        for line in self.note.lines() {
            let glyphs = glyphs(line, scale);
            let mut pen = if right {
                x + self.width * 2.
            } else {
                x - self.width * 2. - glyphs.clone().map(|(_, w)| w).sum::<f32>()
            };
            for (id, advance) in glyphs {
                for contour in glyph(font, id) {
                    paths.push(
                        contour
                            .iter()
                            .map(|[u, v]| [pen + u * scale, y + v * scale])
                            .collect(),
                    );
                }
                pen += advance;
            }
            y += em * 1.2;
        }
        paths
    }

    pub fn default_elbow(&mut self, paper: Point) {
        let [x, y] = self.points[0];
        let dx = if x < paper[0] * 0.5 { 1. } else { -1. };
        let dy = if y < paper[1] * 0.5 { 1. } else { -1. };
        self.points.push([
            x + dx * (self.width * 24.).min(paper[0] * 0.2),
            y + dy * (self.width * 16.).min(paper[1] * 0.2),
        ]);
    }
}
