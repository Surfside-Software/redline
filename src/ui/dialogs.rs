use super::*;
use rune::{Key, text_input};
use std::path::Path;

const WIDTH: f32 = 494.;
const INNER: f32 = WIDTH - 44.;

fn panel(title: &str, i: &'static Icon, tint: u32) -> El {
    col()
        .key("panel")
        .role("dialog")
        .label(title)
        .modal(false, State::dismiss)
        .w(WIDTH)
        .padding(22.)
        .gap(15.)
        .fill(c(SURFACE))
        .border(1., c(0x4a505b))
        .radius(13.)
        .shadow(14., 38., Color::BLACK.alpha(0.42))
        .child(
            row()
                .w_full()
                .items_center()
                .gap(10.)
                .child(symbol(i, 21., tint))
                .child(label(title, 18., 650., WHITE))
                .child(gap())
                .child(square(
                    "close-panel",
                    "Close  ·  Esc",
                    &CLOSE,
                    true,
                    |s, _| s.dismiss(),
                )),
        )
}
fn description(value: impl Into<String>) -> El {
    label(value, 13.5, 450., INK)
        .w(INNER)
        .wrap()
        .wrap_anywhere()
        .max_lines(7)
}

fn cancel() -> El {
    action("cancel", "Cancel", true, |s, _| s.dismiss())
        .h(34.)
        .px(12.)
        .child(label("Cancel", 13., 550., INK))
}

fn field() -> El {
    el().fill(c(PANEL))
        .radius(7.)
        .border(1., c(0x535966))
        .padding(11.)
        .w_full()
}

fn editor(s: &State) -> El {
    text_input(&s.input, TextStyle::new(14., 450.))
        .w_full()
        .color(c(WHITE))
        .on_edit(|s: &mut State| &mut s.input)
}

fn open(s: &mut State, path: &Path) {
    if let Err(e) = open::that_detached(path) {
        s.error(format!("Cannot open {}. {e}", path.display()));
    }
}

fn delivery(s: &State) -> El {
    let d = s.delivery.as_ref().expect("delivered review");
    let name = d.path.file_name().unwrap_or_default().to_string_lossy();
    let count = match d.count {
        1 => "1 mark".to_string(),
        n => format!("{n} marks"),
    };
    let video = if d.video { " · Narrated video" } else { "" };
    let mut contents=panel("Review ready",&CHECK,GREEN)
        .child(col().w_full().gap(7.).fill(c(PANEL)).radius(7.).padding(14.)
            .child(label(name.as_ref(),14.,600.,WHITE).w(INNER-28.).max_lines(2).wrap().wrap_anywhere())
            .child(label(format!("{count}{video}  ·  Source included"),12.,490.,MUTED)))
        .child(description("Share this ZIP with the agent. START-HERE.md connects each correction to its sheet and the final marks."));
    if d.warning.is_some() {
        contents=contents.child(description("The annotated PDF could not be written. The ZIP includes marked sheet images and the untouched original."));
    }
    if d.video && s.take.is_some() {
        contents = contents.child(
            action("play", "Play recording", true, |s, _| {
                if let Some(take) = &s.take {
                    open(s, &take.dir.join("review.mp4"));
                }
            })
            .h(29.)
            .px(8.)
            .gap(7.)
            .child(symbol(&PLAY, 15., INK))
            .child(label("Play recording", 13., 550., INK)),
        );
    }
    let location = d.path.clone();
    contents.child(
        row()
            .w_full()
            .items_center()
            .gap(9.)
            .child(button(
                "folder",
                "Show folder",
                &FOLDER,
                false,
                true,
                move |s, _| {
                    if let Some(parent) = location.parent() {
                        open(s, parent);
                    }
                },
            ))
            .child(gap())
            .child(button(
                "prompt",
                if s.copied {
                    "Prompt copied"
                } else {
                    "Copy agent prompt"
                },
                if s.copied { &CHECK } else { &COPY },
                true,
                true,
                move |s, tx| {
                    s.delivery.as_ref().unwrap().copy_prompt(tx);
                },
            )),
    )
}

fn shortcuts(h: f32) -> El {
    let mut items = col().gap(5.);
    for (keys, what) in [
        ("Ctrl O    /    Ctrl G", "Open plan    /    Go to sheet"),
        ("Page Up    /    Page Down", "Previous    /    Next sheet"),
        (
            "Q    /    Shift + sheet change",
            "Last sheet    /    Match view",
        ),
        ("Alt + ←    /    →", "Back    /    Forward in view history"),
        ("B    /    J", "Toggle sidebar    /    Continuous view"),
        (
            "Wheel    /    Ctrl + wheel",
            "Scroll sheets    /    Zoom at pointer",
        ),
        ("F    /    Double middle-click", "Fit sheet"),
        ("Middle or right drag", "Pan with any tool"),
        (
            "Hold Space    /    Hold I",
            "Pan when idle    /    Hide marks",
        ),
        ("V    /    Delete", "Select and adjust    /    Delete mark"),
        (
            "Ctrl + drag    /    Alt + drag",
            "Duplicate    /    Temporarily erase",
        ),
        (
            "Hold Shift while drawing",
            "Straight lines, squares and circles",
        ),
        ("H    /    L", "Pan    /    Laser pointer"),
        (
            "P    /    M    /    A",
            "Pen    /    Highlighter    /    Arrow",
        ),
        (
            "R    /    O    /    C",
            "Rectangle    /    Ellipse    /    Cloud",
        ),
        ("N    /    E", "MLeader    /    Eraser"),
        (
            "Shift + click in MLeader",
            "Add another target to the callout",
        ),
        (
            "Ctrl Z    /    Ctrl Shift Z",
            "Undo    /    Redo on this sheet",
        ),
        ("Ctrl R    /    Space", "Record or finish    /    Pause"),
        ("Ctrl S", "Export review package"),
    ] {
        items = items.child(
            row()
                .items_center()
                .w_full()
                .child(label(what, 13., 500., INK))
                .child(gap())
                .child(label(keys, 12.5, 570., MUTED)),
        );
    }
    panel("Keyboard shortcuts", &HELP, WHITE)
        .child(
            col()
                .w(INNER)
                .max_h(h - 178.)
                .scroll(rune::ScrollSpec::default())
                .child(items),
        )
        .child(rule())
        .child(description(
            "In single-sheet view the wheel zooms without Ctrl.",
        ))
}

fn settings(s: &State) -> El {
    let mut body=panel("Review settings",&SETTINGS,WHITE)
        .child(label("Review folder",13.,620.,WHITE))
        .child(field().child(label(s.output.display().to_string(),13.,470.,INK).w(INNER-22.).wrap().wrap_anywhere().max_lines(3)))
        .child(row().w_full().gap(10.)
            .child(button("change-folder","Choose folder",&FOLDER,false,true,State::change_folder))
            .child(button("open-folder","Open folder",&RIGHT,false,true,|s,_|{
                let dir=s.output.clone();
                match std::fs::create_dir_all(&dir){Ok(())=>open(s,&dir),Err(e)=>s.error(e.to_string())}
            })))
        .child(rule())
        .child(description("Recording captures the plan viewport and default microphone. Finishing creates a ZIP here. Other windows and the desktop stay out of the video."));
    if s.take.is_some() {
        body = body.child(
            action(
                "include-audio",
                "Include the last recording in new exports",
                true,
                |s, _| s.include_take = !s.include_take,
            )
            .h(29.)
            .gap(8.)
            .child(
                el().size(18., 18.)
                    .radius(4.)
                    .border(1., c(MUTED))
                    .fill(c(if s.include_take { RED } else { PANEL }))
                    .center()
                    .child(symbol(
                        &CHECK,
                        15.,
                        if s.include_take { WHITE } else { PANEL },
                    )),
            )
            .child(label(
                "Include the last recording in new exports",
                13.,
                550.,
                INK,
            )),
        );
    }
    body.child(description("Draft marks are saved locally for each exact plan revision. Every review package includes a copy of the full source plan."))
        .child(row().w_full().child(gap()).child(button("done","Done",&CHECK,true,true,|s,_|s.dismiss())))
}

fn sheet_picker(s: &State, selected: usize) -> El {
    let matches = s.sheet_matches();
    let count = matches.len();
    let field = field()
        .child(
            editor(s)
                .key("page-input")
                .label("Page, sheet label or title")
                .single_line()
                .placeholder(
                    format!("Page 1–{}, sheet label or title", s.doc.plan.sheets.len()),
                    c(MUTED),
                )
                .on_submit(|s: &mut State, tx| s.submit_jump(tx.mods().shift)),
        )
        .on_key_preview(move |s: &mut State, ev, _| {
            let Dialog::Jump(pos) = &mut s.dialog else {
                return false;
            };
            match ev.key {
                Key::Down => *pos = (*pos + 1).min(count.saturating_sub(1)),
                Key::Up => *pos = pos.saturating_sub(1),
                Key::Enter => return false,
                _ => {
                    *pos = 0;
                    return false;
                }
            }
            true
        });
    let mut body = panel("Go to sheet", &RAIL, WHITE).child(field);
    if count > 0 {
        let mut rows = col().key("matching-sheets").w_full().gap(3.);
        let start = selected.saturating_sub(2).min(count.saturating_sub(5));
        for (i, &n) in matches.iter().enumerate().skip(start).take(5) {
            let sheet = &s.doc.plan.sheets[n - 1];
            let title = match (&sheet.title, sheet.label == n.to_string()) {
                (Some(t), false) => format!("{}   ·   {t}", sheet.label),
                (Some(t), true) => t.clone(),
                (None, false) => sheet.label.clone(),
                (None, true) => format!("Page {n}"),
            };
            let mut pick = action(format!("match-{n}"), &title, true, move |s, tx| {
                s.dismiss();
                s.switch_page(n, tx.mods().shift);
            })
            .w_full()
            .h(37.)
            .px(11.)
            .gap(12.);
            if i == selected {
                pick = pick.fill(c(TINT));
            }
            rows = rows.child(
                pick.child(
                    label(
                        format!("{n:02}"),
                        12.,
                        580.,
                        if i == selected { ACCENT } else { MUTED },
                    )
                    .w(34.),
                )
                .child(
                    label(title, 13., 550., WHITE)
                        .truncate_fade()
                        .grow(1.)
                        .min_w(0.),
                ),
            );
        }
        body = body.child(rows);
    }
    let hint = match count {
        0 if s.input.text.trim().is_empty() => "".to_string(),
        0 => "No matching sheet".to_string(),
        1 => "1 matching sheet".to_string(),
        _ => format!("{} of {count}   ·   ↑ ↓ to navigate", selected + 1),
    };
    body.child(
        row()
            .w_full()
            .items_center()
            .gap(6.)
            .child(label(hint, 12., 490., MUTED))
            .child(gap())
            .child(cancel())
            .child(button(
                "go",
                "Go to sheet",
                &RIGHT,
                true,
                selected < count,
                |s, tx| s.submit_jump(tx.mods().shift),
            )),
    )
}

pub fn view(s: &State, w: f32, h: f32) -> El {
    let content = match &s.dialog {
        Dialog::None => return el(),
        Dialog::Note(mark) => {
            let new = mark.note.is_empty();
            let title = if mark.tool==Tool::MLeader {
                format!("{} MLeader #{}", if new { "Add" } else { "Edit" }, mark.id)
            }else{
                format!("{} #{} · {}",mark.tool.label(),mark.id, if new{"Add note"}else{"Edit note"})
            };
            let blank=s.input.text.trim().is_empty();
            let remove=!new && blank && mark.tool!=Tool::MLeader;
            panel(&title, icons::tool(mark.tool), ACCENT)
                .child(
                    field().child(
                        editor(s)
                            .key("note-input")
                            .label("Review note")
                            .h(91.)
                            .wrap()
                            .placeholder("What should change here?", c(MUTED))
                            .on_submit(|s: &mut State, _| s.submit_note()),
                    ),
                )
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(7.)
                        .child(label("Shift Enter for a new line", 12., 450., MUTED))
                        .child(gap())
                        .child(cancel())
                        .child(button(
                            "save-note",
                            if remove {"Remove note"}else if new { "Add note" } else { "Save note" },
                            if remove {&TRASH}else{&CHECK},
                            true,
                            remove || !blank,
                            |s, _| s.submit_note(),
                        )),
                )
        }
        Dialog::Jump(selected) => sheet_picker(s,*selected),
        Dialog::Delivery => delivery(s),
        Dialog::Settings => settings(s),
        Dialog::Help => shortcuts(h),
        Dialog::Error(msg) => panel("Review needs attention", &WARNING, ACCENT)
            .child(description(msg))
            .child(row().w_full().child(gap()).child(button(
                "ok",
                "OK",
                &CHECK,
                true,
                true,
                |s, _| s.dismiss(),
            ))),
        Dialog::Clear => panel("Clear this sheet?", &TRASH, ACCENT)
            .child(description(
                "This removes all marks on this sheet. Undo restores them together.",
            ))
            .child(
                row()
                    .w_full()
                    .gap(8.)
                    .child(gap())
                    .child(cancel())
                    .child(button(
                        "clear-confirm",
                        "Clear marks",
                        &TRASH,
                        true,
                        true,
                        |s, _| s.clear(),
                    )),
            ),
        Dialog::Unsaved => panel("This draft could not be saved",&WARNING,ACCENT)
            .child(description("Export your review to keep the latest changes. Closing now will discard unsaved edits."))
            .child(row().w_full().items_center().gap(9.)
                .child(action("discard", "Close without saving",true,|_,tx| tx.close_window())
                    .px(8.).h(34.).child(label("Close without saving",13.,550.,INK)))
                .child(gap())
                .child(button("save-review","Export review",&EXPORT,true,true, |s,_| {s.dismiss();s.package(false);}))),
        Dialog::Close => {
            if s.session.is_some() {
                panel("Recording in progress", &MIC, ACCENT)
                    .child(description(
                        "Finish and save the review before closing Redline.",
                    ))
                    .child(
                        row()
                            .w_full()
                            .gap(8.)
                            .child(gap())
                            .child(cancel())
                            .child(button(
                                "finish",
                                "Finish recording",
                                &EXPORT,
                                true,
                                true,
                                |s, _| s.toggle(),
                            )),
                    )
            } else {
                panel("Saving review", &PACKAGE, WHITE).child(description(
                    "The review is still exporting. Redline will show the ZIP when it is ready.",
                ))
            }
        }
    };
    el().key("overlay")
        .absolute(0., 0.)
        .size(w, h)
        .fill(Color::BLACK.alpha(0.54))
        .center()
        .child(content)
}
