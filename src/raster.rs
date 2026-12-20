//! A sharp viewport over a reusable whole-sheet image. Keep at most one render
//! in flight so a long wheel gesture never queues dozens of obsolete pages.
use crate::{
    document::{Plan, Region},
    view::Projection,
};
use rune::{Latest, Pixels};
use std::{collections::BTreeMap, ops::Range, sync::Arc};

const BATCH: usize = 48;
const VISIBLE_BASES: usize = 4;
const MAX_BASE: u32 = 1728;

// Reuse a resolution tier throughout a wheel gesture. Only zoomed-in
// sheets need a full-size base underneath their cropped detail tile.
fn resolution(p: Projection, density: f32) -> u32 {
    let longest = p.paper[0].max(p.paper[1]) * p.scale * density;
    if longest <= 640. {
        640
    } else if longest <= 1152. {
        1152
    } else {
        MAX_BASE
    }
}
#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Base(u32),
    Detail,
    Thumbnail,
}

#[derive(PartialEq, Clone, Copy)]
struct Request {
    index: usize,
    region: Region,
    kind: Kind,
}

impl Request {
    fn full(plan: &Plan, index: usize, kind: Kind) -> Self {
        let size = if let Kind::Base(size) = kind {
            size
        } else {
            304
        };
        Self {
            index,
            region: Region::fit(plan.sheets[index].size, size),
            kind,
        }
    }
    fn render(self, plan: &Plan) -> Result<Pixels, String> {
        let pix = plan.render(self.index, self.region)?;
        Ok(Pixels::from_rgba(pix.width(), pix.height(), pix.take()))
    }
}

struct Tile {
    request: Request,
    pixels: Pixels,
}

pub struct Raster {
    bases: BTreeMap<usize, Tile>,
    details: BTreeMap<usize, Tile>,
    thumbs: BTreeMap<usize, Pixels>,
    worker: Latest<(Request, Result<Pixels, String>)>,
    failed: Option<Request>,
}

pub fn batch(index: usize, count: usize) -> Range<usize> {
    let start = index / BATCH * BATCH;
    start..(start + BATCH).min(count)
}

impl Raster {
    pub fn new(plan: &Plan, index: usize) -> Result<Self, String> {
        let request = Request::full(plan, index, Kind::Base(1152));
        let base = Tile {
            request,
            pixels: request.render(plan)?,
        };
        Ok(Self {
            bases: BTreeMap::from([(index, base)]),
            details: BTreeMap::new(),
            thumbs: BTreeMap::new(),
            worker: Latest::default(),
            failed: None,
        })
    }

    pub fn thumbnail(&self, index: usize) -> Option<&Pixels> {
        self.thumbs.get(&index)
    }
    pub fn base(&self, index: usize) -> Option<&Pixels> {
        self.bases
            .get(&index)
            .map(|t| &t.pixels)
            .or_else(|| self.thumbnail(index))
    }
    pub fn detail(&self, index: usize) -> Option<(Region, &Pixels)> {
        self.details
            .get(&index)
            .map(|t| (t.request.region, &t.pixels))
    }

    fn next(
        &self,
        plan: &Plan,
        visible: &[(usize, Projection)],
        density: f32,
        sidebar: bool,
    ) -> Option<Request> {
        let index = visible[0].0;
        let missing = |i, kind| {
            let request = Request::full(plan, i, kind);
            let ready = match kind {
                Kind::Base(size) => self.bases.get(&i).is_some_and(
                    |t| matches!(t.request.kind, Kind::Base(cached) if cached >= size),
                ),
                _ => self.thumbs.contains_key(&i),
            };
            (!ready && self.failed != Some(request)).then_some(request)
        };
        for (n, &(i, p)) in visible.iter().enumerate() {
            let kind = if n < VISIBLE_BASES {
                Kind::Base(resolution(p, density))
            } else {
                Kind::Thumbnail
            };
            if let Some(request) = missing(i, kind) {
                return Some(request);
            }
        }
        for &(i, p) in visible.iter().take(VISIBLE_BASES) {
            let [w, h] = Region::fit(p.paper, MAX_BASE).full;
            if let Some(region) = p.region(density, 96)
                && (region.full[0] > w || region.full[1] > h)
                && !self.details.get(&i).is_some_and(|tile| {
                    let old = tile.request.region;
                    old.full == region.full
                        && p.region(density, 0).is_some_and(|view| {
                            (0..2).all(|n| {
                                old.origin[n] <= view.origin[n]
                                    && old.origin[n] + old.size[n] >= view.origin[n] + view.size[n]
                            })
                        })
                })
            {
                let request = Request {
                    index: i,
                    region,
                    kind: Kind::Detail,
                };
                if self.failed != Some(request) {
                    return Some(request);
                }
            }
        }
        // Warm both edges of a zoomed-out stack, even with the rail hidden.
        if visible.len() > 1 {
            let first = visible.iter().map(|v| v.0).min()?;
            let last = visible.iter().map(|v| v.0).max()?;
            for i in [Some(last + 1), first.checked_sub(1)].into_iter().flatten() {
                if i < plan.sheets.len()
                    && let Some(r) = missing(i, Kind::Base(640))
                {
                    return Some(r);
                }
            }
        }
        if !sidebar {
            return None;
        }
        // Jumping near the end of a large set should not wait behind dozens
        // of offscreen thumbnails.
        batch(index, plan.sheets.len())
            .filter_map(|i| missing(i, Kind::Thumbnail))
            .min_by_key(|r| r.index.abs_diff(index))
    }

    pub fn set_waker(&self, wake: rune::Waker) {
        self.worker.set_waker(wake);
    }
    pub fn rendering(&self) -> bool {
        self.worker.is_busy()
    }

    pub fn tick(
        &mut self,
        plan: &Arc<Plan>,
        visible: &[(usize, Projection)],
        density: f32,
        sidebar: bool,
    ) -> Result<bool, String> {
        if self.worker.is_pending() {
            return Ok(false);
        }
        let mut changed = false;
        if let Some((request, result)) = self.worker.take() {
            let pixels = result.inspect_err(|_| self.failed = Some(request))?;
            let tile = Tile { request, pixels };
            match request.kind {
                Kind::Base(_) => {
                    self.bases.insert(request.index, tile);
                }
                Kind::Detail => {
                    self.details.insert(request.index, tile);
                }
                Kind::Thumbnail => {
                    self.thumbs.insert(request.index, tile.pixels);
                }
            }
            changed = (sidebar && request.kind == Kind::Thumbnail)
                || visible.iter().any(|(i, _)| *i == request.index);
        }
        let range = batch(visible[0].0, plan.sheets.len());
        let keep = |n: &usize| visible.iter().take(VISIBLE_BASES).any(|(i, _)| i == n);
        // Keep neighbouring sheets on direction reversals. At most four
        // visible bases plus two small lookahead images, independent of set size.
        let first = visible.iter().map(|v| v.0).min().unwrap();
        let last = visible.iter().map(|v| v.0).max().unwrap();
        self.bases.retain(|n, tile| {
            keep(n)
                || ((n + 1 == first || *n == last + 1)
                    && matches!(tile.request.kind, Kind::Base(640 | 1152)))
        });
        // During zoom, keep drawing the previous crop at its sheet coordinates
        // until the replacement arrives or the base covers the viewport.
        self.details.retain(|n, _| {
            visible.iter().take(VISIBLE_BASES).any(|(i, p)| {
                i == n && p.paper[0].max(p.paper[1]) * p.scale * density > MAX_BASE as f32
            })
        });
        self.thumbs
            .retain(|n, _| range.contains(n) || (first.saturating_sub(2)..=last + 2).contains(n));
        if let Some(request) = self.next(plan, visible, density, sidebar) {
            self.worker
                .request(plan.clone(), move |plan| (request, request.render(&plan)));
        }
        Ok(changed)
    }
}
