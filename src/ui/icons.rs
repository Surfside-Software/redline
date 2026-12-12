//! All controls share a 24-unit drawing grid.
use crate::ink::Tool;
use rune::Icon;

macro_rules! glyph {
    ($name:ident,$d:literal)=>{
        pub static $name:Icon=Icon{name:concat!("redline-",stringify!($name)),view:24.,
        body:concat!("<path d=\"",$d,"\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>")};
    }
}

pub static LOGO: Icon = Icon {
    name: "redline",
    view: 32.,
    body: r#"<path fill="currentColor" d="M2 27 9 5h14.2a6.6 6.6 0 0 1 1.9 12.9L30 27h-6.7l-6-12.8h4.3a2.6 2.6 0 1 0 0-5.2h-8.3L7.6 27Z M10.5 27l4.3-13.8H18L16.2 19H21l1.9 4h-8.1l-1.2 4Z"/>"#,
};

glyph!(
    FOLDER,
    "M3 18V6a2 2 0 0 1 2-2h5l2.5 3H19a2 2 0 0 1 2 2M3 19l2.8-8h16l-2.5 8a1.5 1.5 0 0 1-1.4 1H4.5A1.5 1.5 0 0 1 3 18.5"
);
glyph!(
    EXPORT,
    "M12 3v12m-5-5 5 5 5-5M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4"
);
glyph!(
    PACKAGE,
    "M3 7l9-4 9 4v10l-9 4-9-4ZM3 7l9 4 9-4M12 11v10M7.5 5l9 4v3"
);
glyph!(
    RAIL,
    "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2ZM9 4v16"
);
glyph!(
    PEN,
    "m4 16-1 5 5-1L20.5 7.5a2 2 0 0 0 0-3l-1-1a2 2 0 0 0-3 0L4 16Zm10-10 4 4M4 16l4 4"
);
glyph!(
    MARKER,
    "m8 17-3 3h5l.5-.5M7 15l1-4 9-9 5 5-9 9-4 1ZM10 9l5 5M15 21h6"
);
glyph!(SELECT, "M4 3l16 11-7 1 4 6-3 1-4-6-5 5Z");
glyph!(STACK, "M4 2h16v8H4ZM4 14h16v8H4Z");
glyph!(ARROW, "M4 20 20 4M7 4h13v13");
glyph!(BOX, "M5 5h14q2 0 2 2v10q0 2-2 2H5q-2 0-2-2V7q0-2 2-2Z");
glyph!(OVAL, "M21.5 12a9.5 7.6 0 1 1-19 0 9.5 7.6 0 1 1 19 0Z");
glyph!(
    CLOUD,
    "M7 5a3.1 3.1 0 0 1 5-1 3.35 3.35 0 0 1 5.8 2 3.45 3.45 0 0 1 3 5.5 3.6 3.6 0 0 1-2 6 3.5 3.5 0 0 1-6 2 3.5 3.5 0 0 1-6.3-1 3.6 3.6 0 0 1-3-5.8 3.6 3.6 0 0 1 1-6A3 3 0 0 1 7 5Z"
);
glyph!(
    NOTE,
    "M5 3h14a2 2 0 0 1 2 2v10l-6 6H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2ZM15 21v-6h6M7.5 8h9m-9 4H12"
);
glyph!(
    HAND,
    "M7 12V5a1.65 1.65 0 0 1 3.3 0v5-6.5a1.65 1.65 0 0 1 3.3 0V10 5a1.65 1.65 0 0 1 3.3 0v6-3a1.6 1.6 0 0 1 3.2 0v6a7.7 7.7 0 0 1-7.7 7.7c-3 0-5.2-1.3-6.7-4L2.8 12a1.65 1.65 0 0 1 2.7-1.7L7 12Z"
);
glyph!(
    LASER,
    "M3 18 13 8l3 3L6 21ZM8 13l3 3M16 6l.5-4M18 8l3.5-2M18.5 11l3 .8M12.8 5.5 11 3"
);
glyph!(
    ERASER,
    "m3.5 13.5 10-10a2 2 0 0 1 3 0l4 4a2 2 0 0 1 0 3L11 20H8l-4.5-4a1.8 1.8 0 0 1 0-2.5ZM8 9l7 7m-5 4h11"
);
glyph!(PLUS, "M5 12h14M12 5v14");
glyph!(MINUS, "M5 12h14");
glyph!(LEFT, "m15 5-7 7 7 7");
glyph!(RIGHT, "m9 5 7 7-7 7");
glyph!(UNDO, "M8 5 3 10l5 5M4 10h11a6 6 0 0 1 6 6v2");
glyph!(REDO, "m16 5 5 5-5 5m4-5H9a6 6 0 0 0-6 6v2");
glyph!(FIT, "M8 3H3v5m13-5h5v5M8 21H3v-5m13 5h5v-5M7 9h10v6H7Z");
glyph!(CLOSE, "M5 5l14 14M19 5 5 19");
glyph!(
    HELP,
    "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0ZM9 9a3 3 0 1 1 5 2.3c-1.4 1.2-2 1.3-2 2.7M12 17.5v.15"
);
glyph!(
    SETTINGS,
    "M3 7h4m4 0h10M3 17h10m4 0h4M11 7a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0Zm7 10a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0Z"
);
glyph!(CHECK, "M4 12.5 9.5 18 20 6");
glyph!(
    COPY,
    "M6 15H5q-2 0-2-2V5q0-2 2-2h8q2 0 2 2v1M11 9h8q2 0 2 2v8q0 2-2 2h-8q-2 0-2-2v-8q0-2 2-2Z"
);
glyph!(TRASH, "M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7");
glyph!(PAUSE, "M7 5h2v14H7ZM15 5h2v14h-2Z");
glyph!(PLAY, "m6 4 13 8-13 8Z");
glyph!(
    MIC,
    "M15 5a3 3 0 0 0-6 0v7a3 3 0 0 0 6 0ZM5 10v2a7 7 0 0 0 14 0v-2M12 19v3"
);
glyph!(
    WARNING,
    "M12 9v4M12 17v.2M10.3 4a2 2 0 0 1 3.4 0L22 18a2 2 0 0 1-1.7 3H3.7A2 2 0 0 1 2 18Z"
);

pub fn tool(t: Tool) -> &'static Icon {
    match t {
        Tool::Select => &SELECT,
        Tool::Pan => &HAND,
        Tool::Pointer => &LASER,
        Tool::Pen => &PEN,
        Tool::Highlight => &MARKER,
        Tool::Arrow => &ARROW,
        Tool::Box => &BOX,
        Tool::Oval => &OVAL,
        Tool::Cloud => &CLOUD,
        Tool::Note => &NOTE,
        Tool::Eraser => &ERASER,
    }
}
