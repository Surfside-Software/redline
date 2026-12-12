use super::*;
use crate::{edit::Gesture, ink::Mark, view::Projection};
use rune::{PointerButton, Shape, canvas};

pub(super) fn ink(marks: &[Mark], p: Projection) -> Shape {
    let mut result = Shape::new();
    for m in marks {
        let color = rgb(m.rgb).alpha(m.alpha() as f32 / 255.);
        let ink = m.geometry(Some(p));
        for line in ink.paths {
            let points: Vec<_> = line.into_iter().map(|v| p.screen(v)).collect();
            result = result.stroke(points, (ink.width * p.scale).max(0.6), color);
        }
    }
    result
}

pub fn view(s: &State, w: f32, h: f32, dpi: f32) -> El {
    let mut area = [w - EDGE * 2., h - EDGE * 2.];
    if let Some(session) = &s.session {
        let size = session.timeline.viewport.map(|v| v as f32);
        let k = (area[0] / size[0]).min(area[1] / size[1]);
        area = size.map(|v| v * k);
    }
    let [width, height] = area;
    let sheet = s.doc.board.page();
    let p = sheet.view.project(s.paper(), area);
    let [x, y] = p.offset;
    let [pw, ph] = p.paper.map(|v| v * p.scale);
    let mut page = el().size(pw, ph).absolute(x, y).fill(Color::WHITE);
    if let Some(pix) = s.doc.raster.base(s.index()) {
        page = page.pixels(pix);
    }
    let viewport = el()
        .key("viewport")
        .size(width, height)
        .clip_rounded(0.)
        .on_layout_tx(move |s: &mut State, _, tx| {
            s.area = area;
            s.density = dpi.max(1.);
            tx.wake_after(std::time::Duration::ZERO);
        })
        .child(page);
    // A wheel gesture is bound to the canvas. Keep its place in the node
    // list stable when the renderer fills in the first high-resolution tile.
    let empty = || el().size(0., 0.).absolute(0., 0.);
    let detail = if let Some((region, pix)) = s.doc.raster.detail(s.index()) {
        let [dx, dy, dw, dh] = p.place(region);
        el().size(dw, dh).absolute(dx, dy).pixels(pix)
    } else {
        empty()
    };
    let viewport = viewport.child(detail.key("detail"));
    let mut shape = ink(&sheet.marks, p);
    if let Some(point) = s.doc.board.cursor {
        let [x, y] = p.screen(point);
        for (r, col) in [
            (13., c(0x0072e3).alpha(0.22)),
            (6., Color::WHITE),
            (4.5, c(0x0068e8)),
        ] {
            shape = shape.rounded_rect([x - r, y - r, r * 2., r * 2.], r, col);
        }
    }
    let cursor = if matches!(s.gesture, Gesture::Pan(_)) {
        Cursor::Grabbing
    } else if s.tool == Tool::Pan {
        Cursor::Grab
    } else {
        Cursor::Crosshair
    };
    let marks = canvas(shape)
        .key("sheet")
        .label("Plan viewport")
        .size(width, height)
        .absolute(0., 0.)
        .cursor(cursor)
        .pointer_buttons([PointerButton::Secondary])
        .on_pointer_move_local(|s: &mut State, point, _| {
            if !point.pressing {
                s.pointer([point.x, point.y]);
            }
        })
        .on_hover_change(|s: &mut State, inside, _| {
            if !inside && s.gesture == Gesture::None {
                s.leave();
            }
        })
        .on_wheel(|s: &mut State, e, _| {
            if (0. ..=s.area[0]).contains(&e.x) && (0. ..=s.area[1]).contains(&e.y) {
                s.zoom([e.x, e.y], (e.dy * 0.004).exp());
            }
            true
        })
        .on_drag(|s: &mut State, d, tx| s.drag(d, tx));
    let base = el()
        .key("stage")
        .size(w, h)
        .center()
        .clip_rounded(0.)
        .fill(c(STAGE));
    let shadow = if x >= 0. && y >= 0. && x + pw <= width + 0.01 && y + ph <= height + 0.01 {
        el().size(pw, ph)
            .absolute((w - width) * 0.5 + x, (h - height) * 0.5 + y)
            .fill(c(PANEL))
            .shadow(5., 14., Color::BLACK.alpha(0.32))
    } else {
        empty()
    };
    base.child(shadow.key("shadow"))
        .child(viewport.child(marks))
}
