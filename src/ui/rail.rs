use super::*;
use crate::{raster::batch, view::View};
use rune::{ScrollSpec, canvas};

const TABS: f32 = 43.;

fn tab(s: &State, marks: bool, w: f32) -> El {
    let (name, n) = if marks {
        ("Marks", s.doc.board.count())
    } else {
        ("Sheets", s.doc.plan.sheets.len())
    };
    let active = s.marks_tab == marks;
    let mut item = action(
        if marks { "marks-tab" } else { "sheets-tab" },
        name,
        true,
        move |s, _| {
            s.marks_tab = marks;
            s.pending_scroll = true;
        },
    )
    .size(w, TABS - 1.)
    .gap(6.)
    .radius(0.)
    .child(label(name, 13., 620., if active { WHITE } else { MUTED }))
    .child(label(
        n.to_string(),
        12.,
        600.,
        if active { ACCENT } else { MUTED },
    ));
    if active {
        item = item.child(
            el().size(w - 30., 2.)
                .absolute(15., TABS - 3.)
                .fill(c(ACCENT)),
        );
    }
    item
}

fn page(s: &State, i: usize, w: f32) -> El {
    let sheet = &s.doc.plan.sheets[i];
    let n = i + 1;
    let marks = &s.doc.board.layers[i].marks;
    let active = i == s.index();
    let max = w - 26.;
    let k = (max / sheet.size[0]).min(121. / sheet.size[1]);
    let size = sheet.size.map(|v| v * k);
    let [sw, sh] = size;
    let p = View::fit(sheet.size).project(sheet.size, size);
    let mut image = el()
        .size(sw, sh)
        .fill(c(if s.doc.raster.thumbnail(i).is_some() {
            WHITE
        } else {
            FIELD
        }))
        .clip_rounded(1.);
    if let Some(pixels) = s.doc.raster.thumbnail(i) {
        image = image.pixels(pixels);
    }
    if !s.doc.board.hidden && !marks.is_empty() {
        image = image.child(canvas(stage::ink(marks, p)).size(sw, sh).absolute(0., 0.));
    }
    let mut frame = el().size(sw + 9., sh + 9.).center().radius(4.).child(image);
    if active {
        frame = frame.border(2., c(ACCENT));
    }
    let name = if sheet.label == n.to_string() {
        format!("Page {n}")
    } else {
        sheet.label.clone()
    };
    let mut line = row()
        .w(max)
        .gap(5.)
        .items_center()
        .child(label(&name, 12.5, 640., if active { ACCENT } else { WHITE }).truncate_fade())
        .child(gap());
    if !marks.is_empty() {
        line = line
            .child(el().size(6., 6.).radius(4.).fill(c(ACCENT)))
            .child(label(marks.len().to_string(), 11., 600., INK));
    }
    if sheet.label != n.to_string() {
        line = line.child(label(format!("{n:02}"), 11.5, 500., MUTED));
    }
    let mut block = col().items_center().gap(4.).child(frame).child(line);
    if let Some(title) = &sheet.title {
        block = block.child(label(title, 11.5, 450., MUTED).w(max).wrap().max_lines(2));
    }
    let desc = format!(
        "Page {n} · {name}  {}",
        sheet.title.as_deref().unwrap_or_default()
    );
    action(format!("page-{n}"), desc, true, move |s, tx| {
        s.switch_page(n, tx.mods().shift)
    })
    .w(w)
    .py(8.)
    .child(block)
}

fn pages(s: &State, w: f32, h: f32) -> El {
    let range = batch(s.index(), s.doc.plan.sheets.len());
    let mut list = col().w(w).items_center().py(7.).gap(4.);
    if range.start > 0 {
        let target = range.start;
        list = list.child(button(
            "earlier",
            "Earlier sheets",
            &LEFT,
            false,
            true,
            move |s, tx| s.switch_page(target, tx.mods().shift),
        ));
    }
    for i in range.clone() {
        // Most sheets are unmarked. Their contents only change on thumbnail
        // arrival, activation, resize or a different source revision.
        let build = || page(s, i, w - 16.);
        let item = if s.doc.board.layers[i].marks.is_empty() {
            let version = (
                &s.doc.plan.hash,
                w.to_bits(),
                i == s.index(),
                s.doc.raster.thumbnail(i).is_some(),
            );
            rune::memo(format!("page-{}", i + 1), version, build)
        } else {
            build()
        };
        list = list.child(item);
    }
    if range.end < s.doc.plan.sheets.len() {
        list = list.child(button(
            "later",
            "More sheets",
            &RIGHT,
            false,
            true,
            move |s, tx| s.switch_page(range.end + 1, tx.mods().shift),
        ));
    }
    col()
        .key("pages")
        .on_layout_tx(|s: &mut State, _, tx| s.scroll_current(tx))
        .size(w, h)
        .scroll(ScrollSpec::default())
        .child(list)
}

fn marks(s: &State, w: f32, h: f32) -> El {
    if s.doc.board.count() == 0 {
        return col()
            .size(w, h)
            .items_center()
            .padding(20.)
            .gap(9.)
            .child(el().h(13.))
            .child(symbol(&LEADER, 26., MUTED))
            .child(label("No marks yet", 14., 600., WHITE))
            .child(
                label("Draw on the plan to start the list.", 12.5, 450., MUTED)
                    .w(w - 40.)
                    .wrap(),
            );
    }
    let mut list = col().w(w).py(8.).gap(4.);
    for layer in s.doc.board.layers.iter().filter(|l| !l.marks.is_empty()) {
        let n = layer.page;
        let sheet = &s.doc.plan.sheets[n - 1];
        let title = if sheet.label == n.to_string() {
            format!("Page {n}")
        } else {
            sheet.label.clone()
        };
        let mut titlebar = row()
            .w(w)
            .h(37.)
            .px(13.)
            .items_center()
            .child(
                label(title, 13., 650., if n == s.page() { ACCENT } else { WHITE }).truncate_fade(),
            )
            .child(gap());
        if n == s.page() {
            titlebar = titlebar.child(
                action("clear", "Clear sheet", true, |s, _| {
                    s.dialog = Dialog::Clear
                })
                .px(4.)
                .h(25.)
                .child(label("Clear", 12., 500., MUTED)),
            );
        }
        list = list.child(titlebar);
        for mark in &layer.marks {
            let id = mark.id;
            let mut item = col().gap(5.).w(w - 24.).py(7.).child(
                row()
                    .gap(7.)
                    .items_center()
                    .child(icon(icons::tool(mark.tool), 15.).color(rgb(mark.rgb)))
                    .child(label(
                        format!("#{id}  {}", mark.tool.label()),
                        12.5,
                        580.,
                        INK,
                    )),
            );
            if !mark.note.is_empty() {
                item = item.child(
                    label(&mark.note, 12., 440., INK)
                        .w(w - 24.)
                        .wrap()
                        .max_lines(5),
                );
            }
            list = list.child(
                action(format!("mark-{id}"), "Locate on plan", true, move |s, _| {
                    s.locate(n, id)
                })
                .w(w)
                .radius(0.)
                .child(item),
            );
            let caption = if mark.note.is_empty() {
                "Add note"
            } else {
                "Edit note"
            };
            let mut controls = row().w(w).px(11.).gap(5.).child(
                action(format!("edit-{id}"), caption, true, move |s, tx| {
                    s.switch_page(n, false);
                    if let Some(m) = s.doc.board.page().marks.iter().find(|m| m.id == id) {
                        s.note(m.clone(), tx);
                    }
                })
                .px(6.)
                .h(25.)
                .child(label(caption, 12., 530., MUTED)),
            );
            controls = controls.child(gap()).child(
                action(format!("delete-{id}"), "Remove mark", true, move |s, _| {
                    s.switch_page(n, false);
                    s.remove(id);
                })
                .size(26., 25.)
                .child(symbol(&TRASH, 15., MUTED)),
            );
            list = list.child(controls).child(rule());
        }
    }
    col()
        .key("marks")
        .size(w, h)
        .scroll(ScrollSpec::default())
        .child(list)
}

pub fn view(s: &State, w: f32, h: f32) -> El {
    let tabs = row()
        .size(w, TABS - 1.)
        .child(tab(s, false, w * 0.5))
        .child(tab(s, true, w * 0.5));
    let list = if s.marks_tab {
        marks(s, w, h - TABS)
    } else {
        pages(s, w, h - TABS)
    };
    col()
        .key("rail")
        .size(w, h)
        .fill(c(PANEL))
        .child(tabs)
        .child(rule())
        .child(list)
}
