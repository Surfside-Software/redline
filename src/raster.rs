//! A sharp viewport over a reusable whole-sheet image. Keep at most one render
//! in flight so a long wheel gesture never queues dozens of obsolete pages.
use crate::{
    document::{Plan, Region},
    view::Projection,
};
use rune::Pixels;
use std::{
    collections::BTreeMap,
    ops::Range,
    sync::{Arc, mpsc},
};

const BATCH: usize = 48;
#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Base,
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
        let size = if kind == Kind::Thumbnail { 304 } else { 1728 };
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
    base: Tile,
    detail: Option<Tile>,
    thumbs: BTreeMap<usize, Pixels>,
    requests: mpsc::Sender<Request>,
    ready: mpsc::Receiver<Result<Pixels, String>>,
    busy: Option<Request>,
    failed: Option<Request>,
}

pub fn batch(index: usize, count: usize) -> Range<usize> {
    let start = index / BATCH * BATCH;
    start..(start + BATCH).min(count)
}

impl Raster {
    pub fn new(plan: Arc<Plan>, index: usize) -> Result<Self, String> {
        let render = |i, k| {
            let request = Request::full(&plan, i, k);
            request.render(&plan).map(|pixels| Tile { request, pixels })
        };
        let base = render(index, Kind::Base)?;
        let mut thumbs = BTreeMap::new();
        let mut nearby: Vec<_> = batch(index, plan.sheets.len()).collect();
        nearby.sort_by_key(|i| i.abs_diff(index));
        for i in nearby.into_iter().take(6) {
            if let Ok(tile) = render(i, Kind::Thumbnail) {
                thumbs.insert(i, tile.pixels);
            }
        }
        let (requests, work) = mpsc::channel::<Request>();
        let (send, ready) = mpsc::channel();
        std::thread::spawn(move || {
            for request in work {
                if send.send(request.render(&plan)).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            base,
            detail: None,
            thumbs,
            requests,
            ready,
            busy: None,
            failed: None,
        })
    }

    pub fn thumbnail(&self, index: usize) -> Option<&Pixels> {
        self.thumbs.get(&index)
    }
    pub fn base(&self, index: usize) -> Option<&Pixels> {
        (self.base.request.index == index)
            .then_some(&self.base.pixels)
            .or_else(|| self.thumbnail(index))
    }
    pub fn detail(&self, index: usize) -> Option<(Region, &Pixels)> {
        self.detail
            .as_ref()
            .filter(|t| t.request.index == index)
            .map(|t| (t.request.region, &t.pixels))
    }

    fn next(
        &self,
        plan: &Plan,
        index: usize,
        p: Projection,
        density: f32,
        sidebar: bool,
    ) -> Option<Request> {
        if self.base.request.index != index {
            return Some(Request::full(plan, index, Kind::Base));
        }
        let [w, h] = self.base.request.region.full;
        if let Some(region) = p.region(density, 96)
            && (region.full[0] > w || region.full[1] > h)
            && !self.detail.as_ref().is_some_and(|tile| {
                let old = tile.request.region;
                tile.request.index == index
                    && old.full == region.full
                    && p.region(density, 0).is_some_and(|view| {
                        (0..2).all(|n| {
                            old.origin[n] <= view.origin[n]
                                && old.origin[n] + old.size[n] >= view.origin[n] + view.size[n]
                        })
                    })
            })
        {
            let r = Request {
                index,
                region,
                kind: Kind::Detail,
            };
            if self.failed != Some(r) {
                return Some(r);
            }
        }
        if !sidebar {
            return None;
        }
        // Jumping near the end of a large set should not wait behind dozens
        // of offscreen thumbnails.
        batch(index, plan.sheets.len())
            .filter(|i| !self.thumbs.contains_key(i))
            .map(|i| Request::full(plan, i, Kind::Thumbnail))
            .filter(|r| self.failed != Some(*r))
            .min_by_key(|r| r.index.abs_diff(index))
    }

    pub fn rendering(&self) -> bool {
        self.busy.is_some()
    }

    pub fn tick(
        &mut self,
        plan: &Plan,
        index: usize,
        p: Projection,
        density: f32,
        sidebar: bool,
    ) -> Result<bool, String> {
        let mut changed = false;
        if let Some(request) = self.busy {
            let result = match self.ready.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return Ok(false),
                Err(_) => Err("The plan renderer stopped. Reopen the plan.".into()),
                Ok(v) => v,
            };
            self.busy = None;
            match result {
                Err(e) => {
                    self.failed = Some(request);
                    return Err(e);
                }
                Ok(pixels) => {
                    let tile = Tile { request, pixels };
                    match request.kind {
                        Kind::Base => {
                            self.base = tile;
                            self.detail = None;
                        }
                        Kind::Detail => self.detail = Some(tile),
                        Kind::Thumbnail => {
                            self.thumbs.insert(request.index, tile.pixels);
                        }
                    }
                    changed = true;
                }
            }
        }
        let range = batch(index, plan.sheets.len());
        self.thumbs.retain(|n, _| range.contains(n));
        if let Some(request) = self.next(plan, index, p, density, sidebar)
            && self.failed != Some(request)
        {
            self.requests
                .send(request)
                .map_err(|_| "Reopen this plan to restart rendering.")?;
            self.busy = Some(request);
        }
        Ok(changed)
    }
}
