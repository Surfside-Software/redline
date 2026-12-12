use crate::document::{Point, Region};
use serde::{Deserialize, Serialize};

/// A view is independent of window size. Zoom 1 fits the entire displayed sheet.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct View {
    pub center: Point,
    pub zoom: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Projection {
    pub offset: Point,
    pub scale: f32,
    pub zoom: f32,
    pub paper: Point,
    pub area: Point,
}

impl View {
    pub fn fit(paper: Point) -> Self {
        Self {
            center: paper.map(|v| v * 0.5),
            zoom: 1.,
        }
    }
    pub fn project(self, paper: Point, area: Point) -> Projection {
        let scale = (area[0] / paper[0]).min(area[1] / paper[1]) * self.zoom;
        let offset = [
            area[0] * 0.5 - self.center[0] * scale,
            area[1] * 0.5 - self.center[1] * scale,
        ];
        Projection {
            offset,
            scale,
            zoom: self.zoom,
            paper,
            area,
        }
    }
    pub fn pan(self, projection: Projection, dx: f32, dy: f32) -> Self {
        Self {
            center: [
                self.center[0] - dx / projection.scale,
                self.center[1] - dy / projection.scale,
            ],
            ..self
        }
        .bounded(projection)
    }
    pub fn zoom_at(self, projection: Projection, at: Point, factor: f32) -> Self {
        let target = projection.sheet(at);
        let zoom = (self.zoom * factor).clamp(0.35, 64.);
        let ratio = self.zoom / zoom;
        let center = std::array::from_fn(|i| target[i] + (self.center[i] - target[i]) * ratio);
        Self { center, zoom }.bounded(projection)
    }
    fn bounded(mut self, p: Projection) -> Self {
        let scale = self.project(p.paper, p.area).scale;
        for i in 0..2 {
            let over = (p.area[i] * 0.5 - 48.).max(0.) / scale;
            self.center[i] = self.center[i].clamp(-over, p.paper[i] + over);
        }
        self
    }
}

impl Projection {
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
    pub fn inside(self, p: Point) -> bool {
        (0. ..=self.paper[0]).contains(&p[0]) && (0. ..=self.paper[1]).contains(&p[1])
    }
    pub fn clamp(self, [x, y]: Point) -> Point {
        [x.clamp(0., self.paper[0]), y.clamp(0., self.paper[1])]
    }

    /// A small overscan keeps text sharp on short drags. Only visible pixels are allocated.
    pub fn region(self, density: f32, margin: u32) -> Option<Region> {
        let pixel_ratio = density.min(3584. / self.area[0]).min(2560. / self.area[1]);
        let mut result = Region {
            full: [0; 2],
            origin: [0; 2],
            size: [0; 2],
        };
        for i in 0..2 {
            let full = (self.paper[i] * self.scale * pixel_ratio).round().max(1.) as u32;
            let from = ((-self.offset[i] * pixel_ratio).floor() as u32).saturating_sub(margin);
            let to = (((self.area[i] - self.offset[i]) * pixel_ratio).ceil() as u32)
                .saturating_add(margin)
                .min(full);
            if to <= from {
                return None;
            }
            result.full[i] = full;
            result.origin[i] = from;
            result.size[i] = to - from;
        }
        Some(result)
    }

    pub fn place(self, r: Region) -> [f32; 4] {
        let sx = self.paper[0] * self.scale / r.full[0] as f32;
        let sy = self.paper[1] * self.scale / r.full[1] as f32;
        [
            self.offset[0] + r.origin[0] as f32 * sx,
            self.offset[1] + r.origin[1] as f32 * sy,
            r.size[0] as f32 * sx,
            r.size[1] as f32 * sy,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_anchored_zoom_and_bounded_memory() {
        let size = [2592., 1728.];
        let area = [1600., 900.];
        let v = View::fit(size);
        let at = [351., 287.];
        let before = v.project(size, area);
        let after = v.zoom_at(before, at, 64.).project(size, area);
        let a = after.sheet(at);
        let b = before.sheet(at);
        for i in 0..2 {
            assert!((a[i] - b[i]).abs() < 0.001)
        }
        let crop = after.region(2., 64).unwrap();
        assert!(crop.full[0] > 100000);
        assert!(crop.size[0] <= 3329 && crop.size[1] <= 1929);
        let [x, y, w, h] = after.place(crop);
        assert!(x <= 0. && y <= 0. && w + x >= area[0] && h + y >= area[1]);
    }
}
