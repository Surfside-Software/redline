use super::*;
use crate::{edit::Gesture, ink::Mark, selection::handles, view::Projection};
use rune::{PointerButton, Shape, canvas};

fn draw_mark(mut result: Shape, m: &Mark, p: Projection) -> Shape {
    let color = rgb(m.rgb).alpha(m.alpha() as f32 / 255.);
    let ink = m.geometry(Some(p));
    for line in ink.paths {
        let points: Vec<_> = line.into_iter().map(|v| p.screen(v)).collect();
        result = result.stroke(points, (ink.width * p.scale).max(0.6), color);
    }
    if m.tool == Tool::MLeader {
        let mut text = rune::Path::new();
        for contour in m.lettering() {
            text = text.polygon(contour.into_iter().map(|v| p.screen(v)).collect::<Vec<_>>());
        }
        result = result.fill_path(&text, color);
    }
    result
}

pub(super) fn ink(marks: &[Mark], p: Projection) -> Shape {
    marks
        .iter()
        .fold(Shape::new(), |shape, m| draw_mark(shape, m, p))
}

fn overlay(s: &State, i: usize, p: Projection) -> Shape {
    let mut shape = Shape::new();
    if !s.doc.board.hidden {
        let edit = match &s.gesture {
            Gesture::Edit(edit) if i == s.index() => Some(edit),
            _ => None,
        };
        let marks = &s.doc.board.layers[i].marks;
        for mark in marks {
            if !edit.is_some_and(|e| e.preview.id == mark.id) {
                shape = draw_mark(shape, mark, p);
            }
        }
        if i == s.index()
            && let Gesture::Leader(mark) = &s.gesture
        {
            shape = draw_mark(shape, mark, p);
        }
        if let Some(edit) = edit {
            shape = draw_mark(shape, &edit.preview, p);
        }
        if let Some(mark) = edit
            .map(|e| &e.preview)
            .or_else(|| marks.iter().find(|m| Some(m.id) == s.selected))
        {
            let [x, y, r, b] = mark.bounds();
            let [x, y] = p.screen([x, y]);
            let [r, b] = p.screen([r, b]);
            let blue = c(0x0072e3);
            let pad = 3.;
            shape = shape.stroke(
                vec![
                    [x - pad, y - pad],
                    [r + pad, y - pad],
                    [r + pad, b + pad],
                    [x - pad, b + pad],
                    [x - pad, y - pad],
                ],
                1.,
                blue,
            );
            for point in handles(mark) {
                let [x, y] = p.screen(point);
                shape = shape
                    .rounded_rect([x - 5., y - 5., 10., 10.], 2., blue)
                    .rounded_rect([x - 3., y - 3., 6., 6.], 1., Color::WHITE);
            }
        }
    }
    if i == s.index()
        && let Some(point) = s.doc.board.cursor
    {
        let [x, y] = p.screen(point);
        for (r, col) in [
            (13., c(0x0072e3).alpha(0.22)),
            (6., Color::WHITE),
            (4.5, c(0x0068e8)),
        ] {
            shape = shape.rounded_rect([x - r, y - r, r * 2., r * 2.], r, col);
        }
    }
    shape
}

pub fn view(s: &State, w: f32, h: f32, dpi: f32) -> El {
    let mut area = [w - EDGE * 2., h - EDGE * 2.];
    if let Some(session) = &s.session {
        let size = session.timeline.viewport.map(|v| v as f32);
        let k = (area[0] / size[0]).min(area[1] / size[1]);
        area = size.map(|v| v * k);
    }
    let [width, height] = area;
    let cursor = if matches!(s.gesture, Gesture::Pan { .. }) {
        Cursor::Grabbing
    } else if s.tool == Tool::Pan || s.space_pan {
        Cursor::Grab
    } else if matches!(s.gesture, Gesture::Edit(_)) {
        Cursor::Move
    } else if s.tool == Tool::Select {
        Cursor::Default
    } else {
        Cursor::Crosshair
    };
    // Keep the input node ahead of the variable number of visible sheets and
    // detail tiles. Rune routes the rest of a wheel gesture to this same node.
    let mut viewport = el()
        .key("sheet")
        .label("Plan viewport")
        .size(width, height)
        .clip_rounded(0.)
        .on_layout_tx(move |s: &mut State, _, tx| {
            s.area = area;
            s.density = dpi.max(1.);
            tx.wake_after(std::time::Duration::ZERO);
        })
        .cursor(cursor)
        .pointer_buttons([PointerButton::Middle, PointerButton::Secondary])
        .on_pointer_move_local(|s: &mut State, point, tx| {
            let before = (s.hover_note, s.doc.board.cursor);
            if !point.pressing {
                s.pointer([point.x, point.y]);
            }
            if before == (s.hover_note, s.doc.board.cursor) {
                tx.live_only();
            }
        })
        .on_hover_change(|s: &mut State, inside, _| {
            if !inside && s.gesture == Gesture::None {
                s.leave();
            }
        })
        .on_wheel(|s: &mut State, e, _| {
            if (0. ..=s.area[0]).contains(&e.x) && (0. ..=s.area[1]).contains(&e.y) {
                s.wheel(e);
            }
            true
        })
        .on_drag(|s: &mut State, d, tx| s.drag(d, tx));
    let mut base = el()
        .key("stage")
        // The raster layers must move on the same frame as the ink.
        .instant_changes()
        .size(w, h)
        .center()
        .clip_rounded(0.)
        .fill(c(STAGE));
    let pages = s.doc.board.visible(&s.doc.plan.sheets, area);
    let p = pages[0].1;
    let [x, y] = p.offset;
    let [pw, ph] = p.paper.map(|v| v * p.scale);
    if pages.len() == 1 && x >= 0. && y >= 0. && x + pw <= width + 0.01 && y + ph <= height + 0.01 {
        base = base.child(
            el().key("shadow")
                .size(pw, ph)
                .absolute((w - width) * 0.5 + x, (h - height) * 0.5 + y)
                .fill(c(PANEL))
                .shadow(5., 14., Color::BLACK.alpha(0.32)),
        );
    } else {
        base = base.child(el().key("shadow").size(0., 0.).absolute(0., 0.));
    }
    for &(i, p) in &pages {
        let [x, y] = p.offset;
        let [pw, ph] = p.paper.map(|v| v * p.scale);
        let mut paper = el().size(pw, ph).absolute(x, y).inert();
        if let Some(pix) = s.doc.raster.base(i) {
            paper = paper.pixels(pix);
        } else {
            // Jumping past the warm sheets should never flash a white rectangle.
            paper = paper
                .fill(c(LINE))
                .border(1., c(0x555c66))
                .center()
                .child(label(format!("Loading sheet {}…", i + 1), 12., 500., MUTED));
        }
        if i == s.index() {
            paper = paper.key("paper");
        }
        viewport = viewport.child(paper);
        if let Some((region, pix)) = s.doc.raster.detail(i) {
            let [x, y, w, h] = p.place(region);
            let mut detail = el().size(w, h).absolute(x, y).pixels(pix).inert();
            if i == s.index() {
                detail = detail.key("detail");
            }
            viewport = viewport.child(detail);
        }
    }
    // The live pointer is in active-sheet coordinates even over a neighbour.
    for (i, p) in pages.into_iter().rev() {
        viewport = viewport.child(
            canvas(overlay(s, i, p))
                .size(width, height)
                .absolute(0., 0.)
                .inert(),
        );
    }
    if let Some((id, [x, y])) = s.hover_note
        && let Some(mark) = s
            .doc
            .board
            .layers
            .iter()
            .flat_map(|l| &l.marks)
            .find(|m| m.id == id)
    {
        let tw = 280_f32.min(width - 8.);
        let left = (x + 16.).min(width - tw - 4.);
        let top = if y > height - 130. {
            (y - 126.).max(4.)
        } else {
            y + 16.
        };
        viewport = viewport.child(
            el().key("hover-note")
                .w(tw)
                .padding(10.)
                .absolute(left, top)
                .fill(c(PANEL))
                .border(1., c(LINE))
                .radius(6.)
                .inert()
                .child(
                    label(&mark.note, 13., 500., WHITE)
                        .w(tw - 20.)
                        .wrap()
                        .wrap_anywhere()
                        .max_lines(5),
                ),
        );
    }
    base.child(viewport)
}
