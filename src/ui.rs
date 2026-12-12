use crate::{State, review::*};
use rune::{
    Color, Cursor, Cx, El, LineCap, Phase, PointerButton, Shape, canvas, col, el, row, text,
    tok::type_,
};

fn button(key: &'static str, label: &'static str, bg: u32, f: fn(&mut State)) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .h(34.)
        .px(15.)
        .radius(6.)
        .center()
        .cursor(Cursor::Pointer)
        .fill(Color::srgb(bg))
        .hover(Color::WHITE.alpha(0.14))
        .on_press(move |s: &mut State| f(s))
        .child(text(label).font(type_::TITLE).color(Color::WHITE))
}

fn ink(page: &Page, k: f32) -> Shape {
    let mut shape = Shape::new();
    let red = Color::srgb(0xe02d43);
    for stroke in &page.strokes {
        let points: Vec<_> = stroke
            .iter()
            .map(|&p| page.view.screen(p).map(|v| v * k))
            .collect();
        if let [p] = points.as_slice() {
            shape = shape.line(*p, *p, 4. * k, LineCap::Round, red);
        } else {
            shape = shape.stroke(points, 4. * k, red);
        }
    }
    shape
}

fn stage(s: &State, k: f32) -> El {
    let [w, h] = [W as f32 * k, H as f32 * k];
    let v = s.page.view;
    let [x, y] = v.offset;
    let [pw, ph] = s.plan.size;
    let paper = el()
        .pixels(&s.pixels)
        .size(pw * v.scale * k, ph * v.scale * k)
        .absolute(x * k, y * k);
    let marks = canvas(ink(&s.page, k))
        .key("sheet")
        .size(w, h)
        .absolute(0., 0.)
        .pointer_buttons([PointerButton::Secondary])
        .on_pointer_move_local(move |s: &mut State, p, _| {
            if !p.pressing && s.session.is_some() {
                s.change(Change::Point(s.page.view.sheet([p.x / k, p.y / k])));
            }
        })
        .on_wheel(move |s: &mut State, e, _| {
            let fit = View::fit(s.plan.size).scale;
            let zoom = (s.page.view.scale * (e.dy * 0.004).exp()).clamp(fit * 0.5, fit * 16.);
            s.change(Change::View(s.page.view.zoom([e.x / k, e.y / k], zoom)));
            true
        })
        .on_drag(move |s: &mut State, d, tx| {
            if tx.button() == PointerButton::Secondary {
                if d.phase == Phase::Down {
                    s.pan_start = s.page.view.offset;
                }
                let mut view = s.page.view;
                let [x, y] = s.pan_start;
                view.offset = if d.cancelled() {
                    s.pan_start
                } else {
                    [x + d.dx / k, y + d.dy / k]
                };
                s.change(Change::View(view));
            } else {
                let p = s.page.view.sheet([d.x / k, d.y / k]);
                match d.phase {
                    Phase::Down => s.change(Change::Begin(p)),
                    Phase::Up if d.cancelled() => s.change(Change::Undo),
                    _ => s.change(Change::Ink(p)),
                }
            }
        });
    el().size(w, h)
        .fill(Color::srgb(0x212b37))
        .clip_rounded(3.)
        .child(paper)
        .child(marks)
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (w, h) = cx.window_size();
    let k = ((w - 40.) / W as f32).min((h - 128.) / H as f32).max(0.1);
    let muted = Color::srgb(0xb3c2d3);
    let active = s.session.is_some();
    let (label, bg) = if active {
        ("Stop & save", 0xc12942)
    } else if s.export.is_some() {
        ("Exporting…", 0x394857)
    } else {
        ("Record + mic", 0xc12942)
    };
    let zoom = s.page.view.scale / View::fit(s.plan.size).scale;
    let top = row()
        .w_full()
        .h(64.)
        .px(20.)
        .gap(10.)
        .items_center()
        .fill(Color::srgb(0x19232e))
        .child(el().size(5., 19.).radius(2.).fill(Color::srgb(0xff5469)))
        .child(text("REDLINE").font(type_::TITLE).color(Color::WHITE))
        .child(text(s.name.clone()).font(type_::BODY).color(muted).grow(1.))
        .child(
            text(format!("{:.0}%", zoom * 100.))
                .font(type_::LABEL)
                .color(muted),
        )
        .child(button("fit", "Fit sheet", 0x304050, |s| {
            s.change(Change::View(View::fit(s.plan.size)))
        }))
        .child(button("undo", "Undo", 0x304050, |s| s.change(Change::Undo)))
        .child(button("record", label, bg, State::toggle));
    let bottom = row()
        .w_full()
        .h(40.)
        .px(20.)
        .gap(14.)
        .items_center()
        .child(
            text(s.status.clone())
                .font(type_::LABEL)
                .color(if active { Color::srgb(0xff7687) } else { muted })
                .grow(1.),
        )
        .child(
            text(format!("{} strokes", s.page.strokes.len()))
                .font(type_::LABEL)
                .color(muted),
        )
        .child(
            text("Draw with left drag    /    Pan with right drag    /    Scroll to zoom")
                .font(type_::LABEL)
                .color(muted),
        );
    col()
        .w_full()
        .h_full()
        .fill(Color::srgb(0x10171f))
        .child(top)
        .child(el().grow(1.).w_full().center().child(stage(s, k)))
        .child(bottom)
}
