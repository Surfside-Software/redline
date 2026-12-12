use crate::review::{Point, View};
use resvg::{
    tiny_skia::{Color, Pixmap, Transform},
    usvg,
};

pub struct Plan {
    pub source: Vec<u8>,
    pub size: Point,
    pub image: Pixmap,
}

impl Plan {
    pub fn load(source: Vec<u8>) -> Result<Self, String> {
        let mut options = usvg::Options::default();
        let db = options.fontdb_mut();
        db.load_system_fonts();
        // fontdb's defaults can name fonts missing on Linux. usvg silently
        // omits labels if neither the requested face nor the generic exists.
        let family = |names: &[&'static str]| {
            names.iter().copied().find(|name| {
                db.faces()
                    .any(|face| face.families.iter().any(|(family, _)| family == name))
            })
        };
        let sans = family(&[
            "Arial",
            "Liberation Sans",
            "DejaVu Sans",
            "Noto Sans",
            "Segoe UI",
        ]);
        let mono = family(&[
            "Consolas",
            "Liberation Mono",
            "DejaVu Sans Mono",
            "Noto Sans Mono",
        ]);
        let serif = family(&[
            "Times New Roman",
            "Liberation Serif",
            "DejaVu Serif",
            "Noto Serif",
        ]);
        if let Some(name) = sans {
            db.set_sans_serif_family(name);
        }
        if let Some(name) = mono.or(sans) {
            db.set_monospace_family(name);
        }
        if let Some(name) = serif.or(sans) {
            db.set_serif_family(name);
        }
        // Review only embedded content. Do not follow filesystem links in a sheet.
        options.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let tree = usvg::Tree::from_data(&source, &options).map_err(|e| e.to_string())?;
        let size = [tree.size().width(), tree.size().height()];
        let scale = View::fit(size).scale * 2.;
        let mut image = Pixmap::new(
            (size[0] * scale).ceil() as u32,
            (size[1] * scale).ceil() as u32,
        )
        .ok_or("Invalid sheet size")?;
        image.fill(Color::WHITE);
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale),
            &mut image.as_mut(),
        );
        Ok(Self {
            source,
            size,
            image,
        })
    }
}
