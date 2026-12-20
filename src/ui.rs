mod dialogs;
mod icons;
mod rail;
mod stage;
use crate::{COLORS, Dialog, State, WIDTHS, ink::Tool};
use icons::*;
use rune::{Color, Cursor, Cx, El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_media::RecorderState;

const HEADER: f32 = 60.;
const BAR: f32 = 53.;
const FOOT: f32 = 42.;
const EDGE: f32 = 18.;
const PANEL: u32 = 0x191c21;
const SURFACE: u32 = 0x21252b;
const STAGE: u32 = 0x30353c;
const FIELD: u32 = 0x30353c;
const LINE: u32 = 0x393e46;
const WHITE: u32 = 0xf6f7fa;
const INK: u32 = 0xd3d8df;
const MUTED: u32 = 0xa5aeba;
const ACCENT: u32 = 0xff6879;
const RED: u32 = 0xcb243e;
const TINT: u32 = 0x492933;
const GREEN: u32 = 0x6bd7a7;

fn c(hex: u32) -> Color {
    Color::srgb(hex)
}
fn rgb([r, g, b]: [u8; 3]) -> Color {
    Color::srgb_u8(r, g, b)
}
fn label(t: impl Into<String>, size: f32, weight: f32, color: u32) -> El {
    text(t.into())
        .font(TextStyle::new(size, weight))
        .color(c(color))
}
fn gap() -> El {
    el().grow(1.)
}
fn divider() -> El {
    el().size(1., 22.).fill(c(LINE))
}
fn rule() -> El {
    el().w_full().h(1.).fill(c(LINE))
}
fn symbol(i: &'static Icon, size: f32, color: u32) -> El {
    icon(i, size).color(c(color))
}

fn action(
    key: impl Into<String>,
    hint: impl Into<String>,
    enabled: bool,
    press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let hint = hint.into();
    let button = row()
        .key(key.into())
        .role("button")
        .label(hint.clone())
        .help(hint)
        .center()
        .focusable(enabled)
        .focus_ring(2., 2., c(ACCENT))
        .radius(6.);
    if enabled {
        button
            .cursor(Cursor::Pointer)
            .hover(Color::WHITE.alpha(0.08))
            .on_press(press)
    } else {
        button.opacity(0.4)
    }
}

fn button(
    key: &str,
    title: &str,
    glyph: &'static Icon,
    primary: bool,
    enabled: bool,
    press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let mut b = action(key, title, enabled, press)
        .h(34.)
        .px(13.)
        .gap(8.)
        .fill(c(if primary { RED } else { FIELD }))
        .child(symbol(glyph, 17., WHITE))
        .child(label(title, 13., 600., WHITE));
    if !primary {
        b = b.border(1., c(0x464c55));
    }
    b
}

fn square(
    key: &str,
    title: &str,
    glyph: &'static Icon,
    enabled: bool,
    press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    action(key, title, enabled, press)
        .size(32., 32.)
        .child(symbol(glyph, 18., INK))
}

fn recording(s: &State, compact: bool) -> El {
    let mut bar = row().items_center().gap(8.);
    if let Some(take) = &s.session {
        let (state, t, level) = take.display();
        let interrupted = matches!(state, RecorderState::Interrupted(_));
        let paused = state == RecorderState::Paused || interrupted;
        let value = if interrupted {
            "Stopped".into()
        } else if state == RecorderState::Starting {
            "Starting…".into()
        } else {
            format!("{:02}:{:02}", t / 60, t % 60)
        };
        bar = bar
            .child(
                el().size(9., 9.)
                    .radius(5.)
                    .fill(c(if paused { MUTED } else { ACCENT })),
            )
            .child(label(value, 14., 650., WHITE).w(60.));
        if !compact {
            let mut meter = row().gap(2.).items_center().px(5.);
            for i in 0..12 {
                meter = meter.child(el().size(3., 13.).radius(1.).fill(c(if i < level {
                    GREEN
                } else {
                    LINE
                })));
            }
            bar = bar.child(symbol(&MIC, 16., MUTED)).child(meter);
        }
        bar.child(
            square(
                "pause",
                if paused {
                    "Resume  ·  Space"
                } else {
                    "Pause  ·  Space"
                },
                if paused { &PLAY } else { &PAUSE },
                !interrupted,
                |s, _| s.pause(),
            )
            .fill(c(FIELD)),
        )
        .child(
            action(
                "record",
                "Finish recording and export  ·  Ctrl R",
                true,
                |s, _| s.toggle(),
            )
            .h(34.)
            .px(15.)
            .gap(8.)
            .fill(c(RED))
            .child(el().size(10., 10.).radius(2.).fill(Color::WHITE))
            .child(label("Finish", 13., 600., WHITE)),
        )
    } else if s.busy() {
        let status = match s.encoding {
            Some(p @ 0..=99) => format!("Encoding video  {p}%"),
            _ if s.loading.is_busy() => "Opening plan…".into(),
            _ if s.encoder_check.is_busy() => "Preparing recording…".into(),
            _ => "Packaging review…".into(),
        };
        let mut block = col().w(166.).gap(7.).child(label(status, 13., 590., WHITE));
        if let Some(p) = s.encoding {
            block = block.child(
                el().size(166., 3.).radius(1.5).fill(c(LINE)).child(
                    el().size(1.66 * f32::from(p), 3.)
                        .radius(1.5)
                        .fill(c(ACCENT)),
                ),
            );
        }
        bar.child(block)
    } else {
        bar.child(
            action(
                "record",
                "Record viewport and microphone  ·  Ctrl R",
                true,
                |s, _| s.toggle(),
            )
            .h(34.)
            .px(14.)
            .gap(9.)
            .fill(c(SURFACE))
            .border(1., c(0x464c55))
            .child(el().size(10., 10.).radius(6.).fill(c(0xff4d61)))
            .child(label("Record", 13., 600., WHITE)),
        )
        .child(
            button("export", "Export", &EXPORT, false, true, |s, _| {
                s.package(false)
            })
            .help(if s.take.is_some() && s.include_take {
                "Export with video  ·  Ctrl S"
            } else {
                "Export review  ·  Ctrl S"
            }),
        )
        .child(
            button("export-prompt", "Prompt", &COPY, true, true, |s, _| {
                s.package(true)
            })
            .help("Export review and copy an agent prompt with the ZIP path"),
        )
    }
}

fn header(s: &State, w: f32) -> El {
    let compact = w < 990.;
    let mut head = row()
        .size(w, HEADER)
        .items_center()
        .px(if compact { 12. } else { 18. })
        .gap(14.)
        .fill(c(PANEL));
    head = head.child(symbol(&LOGO, 30., WHITE)).child(
        action(
            "open",
            "Open PDF or SVG  ·  Ctrl O",
            !s.locked(),
            State::open,
        )
        .px(9.)
        .h(34.)
        .gap(8.)
        .child(symbol(&FOLDER, 18., INK))
        .child(label("Open", 13., 550., INK)),
    );
    let mut name = row().items_center().gap(9.).grow(1.).min_w(0.);
    name = name.child(
        label(&s.doc.name, 14., 580., WHITE)
            .truncate_fade()
            .help(&s.doc.name),
    );
    head.child(name).child(recording(s, compact)).child(square(
        "settings",
        "Review settings",
        &SETTINGS,
        !s.locked(),
        |s, _| s.dialog = Dialog::Settings,
    ))
}

fn tools(s: &State, w: f32) -> El {
    let compact = w < 900.;
    let size = if compact { 30. } else { 35. };
    let history = &s.doc.history[s.index()];
    let mut bar = row()
        .size(w, BAR)
        .px(if compact { 9. } else { 16. })
        .items_center()
        .gap(if compact { 7. } else { 12. })
        .fill(c(SURFACE));
    bar = bar
        .child(square(
            "sidebar",
            "Show or hide sheets  ·  B",
            &RAIL,
            true,
            |s, _| {
                s.sidebar = !s.sidebar;
                s.pending_scroll = true;
            },
        ))
        .child(divider())
        .child(
            row()
                .gap(1.)
                .items_center()
                .child(square(
                    "undo",
                    "Undo  ·  Ctrl Z",
                    &UNDO,
                    history.can_undo(),
                    |s, _| s.undo(false),
                ))
                .child(square(
                    "redo",
                    "Redo  ·  Ctrl Shift Z",
                    &REDO,
                    history.can_redo(),
                    |s, _| s.undo(true),
                )),
        );
    let mut drawing = row().items_center().gap(if compact { 0. } else { 3. });
    for t in Tool::ALL {
        if matches!(t, Tool::Pen | Tool::Eraser) {
            drawing = drawing.child(
                el().w(if compact { 3. } else { 9. })
                    .center()
                    .child(divider()),
            );
        }
        let active = s.tool == t;
        let mut b = action(
            format!("tool-{}", t.key()),
            format!("{}  ·  {}", t.label(), t.key()),
            true,
            move |s, _| s.select(t),
        )
        .size(size, 34.);
        if active {
            b = b.fill(c(TINT)).border(1., c(0x844353));
        }
        drawing = drawing.child(b.child(symbol(
            icons::tool(t),
            19.,
            if active { ACCENT } else { INK },
        )));
    }
    bar = bar.child(divider()).child(drawing).child(gap());
    let mut palette = row().items_center().gap(if compact { 0. } else { 3. });
    for (i, color) in COLORS.into_iter().enumerate() {
        let mut b = action(
            format!("color-{i}"),
            ["Red", "Amber", "Yellow", "Green", "Blue"][i],
            true,
            move |s, _| s.color = i,
        )
        .size(if compact { 24. } else { 26. }, 26.)
        .radius(13.);
        if i == s.color {
            b = b.border(1.5, c(WHITE));
        }
        palette = palette.child(b.child(el().size(17., 17.).radius(9.).fill(rgb(color))));
    }
    let mut widths = row().items_center().gap(1.);
    for (i, width) in WIDTHS.into_iter().enumerate() {
        let mut b = action(
            format!("width-{i}"),
            ["Fine", "Medium", "Bold"][i],
            true,
            move |s, _| s.width = i,
        )
        .size(if compact { 25. } else { 30. }, 30.);
        if i == s.width {
            b = b.fill(c(0x3c424b));
        }
        widths = widths.child(
            b.child(
                el().size(16., width)
                    .radius(width * 0.5)
                    .fill(c(if s.width == i { WHITE } else { MUTED })),
            ),
        );
    }
    bar.child(palette).child(divider()).child(widths)
}

fn footer(s: &State, w: f32) -> El {
    let page = s.page();
    let count = s.doc.plan.sheets.len();
    let sheet = &s.doc.plan.sheets[page - 1];
    let zoom = s.doc.board.page().view.zoom;
    let mut bar = row()
        .size(w, FOOT)
        .px(12.)
        .items_center()
        .gap(7.)
        .fill(c(PANEL))
        .child(square(
            "prev",
            "Previous sheet  ·  Page Up",
            &LEFT,
            page > 1,
            |s, tx| s.switch_page(s.page() - 1, tx.mods().shift),
        ))
        .child(
            action("jump", "Go to sheet  ·  Ctrl G", true, State::jump)
                .h(28.)
                .px(8.)
                .gap(6.)
                .child(label(format!("{page}"), 13., 620., WHITE))
                .child(label(format!("of {count}"), 13., 500., MUTED)),
        )
        .child(square(
            "next",
            "Next sheet  ·  Page Down",
            &RIGHT,
            page < count,
            |s, tx| s.switch_page(s.page() + 1, tx.mods().shift),
        ))
        .child(divider());
    if sheet.label != page.to_string() {
        bar = bar.child(
            label(&sheet.label, 12.5, 600., INK)
                .max_w(98.)
                .truncate_fade(),
        );
    }
    bar = bar.child(gap());
    let hint = if s.doc.board.hidden {
        "Marks hidden · Release I to show"
    } else if s.space_pan {
        "Drag to pan · Release Space to return"
    } else if s.export.is_some() {
        "Creating review package…"
    } else if s.loading.is_busy() {
        "Opening plan…"
    } else if let Some(session) = &s.session {
        match session.mic.state() {
            RecorderState::Interrupted(_) => "Microphone disconnected · Finish to save",
            RecorderState::Paused => "Recording paused · Space to resume",
            _ => "Recording the plan viewport and microphone",
        }
    } else if s.doc.draft_error.is_some() {
        "Draft unavailable · Export to save"
    } else {
        match s.tool {
            Tool::Select => "Drag marks or handles · Delete to remove",
            Tool::Pan => "Drag to pan",
            Tool::Pointer => "Point without leaving ink",
            Tool::Pen => "Drag to draw",
            Tool::Highlight => "Drag to highlight",
            Tool::Arrow => "Drag toward the target",
            Tool::MLeader if s.selected.is_some() => {
                "Shift+click to add a leader · Click text to edit"
            }
            Tool::MLeader => "Drag from target to text · Click a mark to edit",
            Tool::Eraser => "Click or drag across marks to erase",
            _ => "Drag between opposite corners",
        }
    };
    if w > 900. {
        bar = bar.child(label(hint, 12., 480., MUTED).truncate_fade());
        if w > 1140. && !s.busy() && s.session.is_none() {
            bar = bar.child(label(
                if s.doc.board.single_page {
                    "·   Middle-drag to pan   ·   Wheel to zoom"
                } else {
                    "·   Middle-drag to pan   ·   Ctrl+wheel to zoom"
                },
                12.,
                450.,
                MUTED,
            ));
        }
    }
    bar = bar.child(gap());
    if s.delivery.is_some() && !s.busy() && s.session.is_none() {
        bar = bar.child(square(
            "last-review",
            "Last review package",
            &PACKAGE,
            true,
            |s, _| s.dialog = Dialog::Delivery,
        ));
    }
    let single = s.doc.board.single_page;
    bar.child(
        square(
            "continuous",
            if single {
                "Single sheet · Switch to continuous · J"
            } else {
                "Continuous · Switch to single sheet · J"
            },
            &STACK,
            true,
            |s, _| s.toggle_layout(),
        )
        .fill(c(if single { PANEL } else { TINT })),
    )
    .child(square(
        "zoom-out",
        "Zoom out  ·  −",
        &MINUS,
        zoom > 0.35,
        |s, _| s.zoom_center(0.8),
    ))
    .child(
        el().w(55.)
            .center()
            .child(label(format!("{:.0}%", 100. * zoom), 13., 560., INK)),
    )
    .child(square(
        "zoom-in",
        "Zoom in  ·  +",
        &PLUS,
        zoom < 64.,
        |s, _| s.zoom_center(1.25),
    ))
    .child(
        action("fit", "Fit sheet  ·  F", true, |s, _| s.fit())
            .px(8.)
            .h(30.)
            .gap(6.)
            .child(symbol(&FIT, 17., INK))
            .child(label("Fit sheet", 12.5, 530., INK)),
    )
    .child(divider())
    .child(square(
        "help",
        "Keyboard shortcuts  ·  ?",
        &HELP,
        true,
        |s, _| s.dialog = Dialog::Help,
    ))
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (w, h) = cx.window_size();
    let mut root =
        col()
            .key("window")
            .size(w, h)
            .fill(c(PANEL))
            .on_drop_files(|s: &mut State, paths, _| {
                if s.dialog == Dialog::None
                    && let Some(path) = paths.first()
                {
                    s.load(path.clone());
                }
            });
    if s.doc.0.is_none() {
        root = root
            .center()
            .gap(16.)
            .child(symbol(&LOGO, 64., WHITE))
            .child(label(
                if s.busy() {
                    "Opening plan…"
                } else {
                    "Drop a PDF or SVG here"
                },
                16.,
                450.,
                INK,
            ))
            .child(button(
                "open",
                "Open plan",
                &FOLDER,
                true,
                !s.locked(),
                State::open,
            ));
        if s.dialog != Dialog::None {
            root = root.child(dialogs::view(s, w, h));
        }
        return root;
    }
    let rail = if !s.sidebar {
        0.
    } else if w < 990. {
        172.
    } else {
        210.
    };
    let height = (h - HEADER - FOOT - BAR - 3.).max(64.);
    let mut body = row().size(w, height).fill(c(STAGE));
    if s.sidebar {
        body = body.child(rail::view(s, rail, height));
    }
    body = body.child(stage::view(s, (w - rail).max(64.), height, cx.env().scale));
    root = root
        .child(header(s, w))
        .child(rule())
        .child(tools(s, w))
        .child(rule())
        .child(body)
        .child(rule())
        .child(footer(s, w));
    if s.dialog != Dialog::None {
        root = root.child(dialogs::view(s, w, h));
    } else if s.busy() {
        // Keep the snapshot being exported identical to the displayed board.
        root = root.child(
            el().key("busy")
                .size(w, h)
                .absolute(0., 0.)
                .hit()
                .modal_trap(),
        );
    }
    root
}
