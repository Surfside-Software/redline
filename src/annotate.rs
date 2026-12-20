//! Add standard, printable Ink annotations without flattening the original drawing.
use crate::{
    document::{Plan, Sheet},
    ink::{Mark, Tool},
    review::Board,
};
use lopdf::{Document, Object, Stream, dictionary, text_string};
use std::fmt::Write;

fn numbers(values: impl IntoIterator<Item = f32>) -> Object {
    Object::Array(values.into_iter().map(Object::from).collect())
}

fn annotation(doc: &mut Document, sheet: &Sheet, mark: &Mark) -> Object {
    let [a, b, c, d, e, f] = sheet.to_pdf.expect("PDF transform");
    let mut paths = mark.geometry(None).paths;
    let mut text = mark.lettering();
    let mut rect = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    for point in paths.iter_mut().chain(&mut text).flatten() {
        let [x, y] = *point;
        *point = [a * x + c * y + e, b * x + d * y + f];
        for i in 0..2 {
            rect[i] = rect[i].min(point[i] - mark.width);
            rect[i + 2] = rect[i + 2].max(point[i] + mark.width);
        }
    }
    let [x0, y0, x1, y1] = rect;
    let [r, g, b] = mark.rgb.map(|v| v as f32 / 255.);
    let alpha = mark.alpha() as f32 / 255.;
    let mut content = format!(
        "q /GS gs 1 J 1 j {:.5} w {r:.5} {g:.5} {b:.5} RG\n",
        mark.width
    );
    let mut ink = Vec::with_capacity(paths.len());
    for path in paths {
        for (index, [x, y]) in path.iter().enumerate() {
            let op = if index == 0 { 'm' } else { 'l' };
            writeln!(content, "{:.5} {:.5} {op}", x - x0, y - y0).unwrap();
        }
        ink.push(numbers(path.into_iter().flatten()));
    }
    content.push_str("S\n");
    if !text.is_empty() {
        writeln!(content, "{r:.5} {g:.5} {b:.5} rg").unwrap();
        for contour in text {
            for (i, [x, y]) in contour.into_iter().enumerate() {
                let op = if i == 0 { 'm' } else { 'l' };
                writeln!(content, "{:.5} {:.5} {op}", x - x0, y - y0).unwrap();
            }
            content.push_str("h\n");
        }
        content.push_str("f\n");
    }
    content.push_str("Q\n");
    // Explicit appearances keep arrows, revision clouds and leader text identical
    // across readers. InkList preserves editable path coordinates in PDF user space.
    let form = doc.add_object(Stream::new(
        dictionary! {
            "Type"=>"XObject","Subtype"=>"Form",
            "BBox"=>numbers([0.,0.,x1-x0,y1-y0]),
            "Resources"=>dictionary!{"ExtGState"=>dictionary!{"GS"=>dictionary!{
                "Type"=>"ExtGState","CA"=>alpha,"ca"=>alpha,
                "BM"=>if mark.tool==Tool::Highlight{"Multiply"}else{"Normal"}
            }}}
        },
        content.into_bytes(),
    ));
    let text = if mark.note.is_empty() {
        mark.tool.label()
    } else {
        &mark.note
    };
    Object::Reference(doc.add_object(dictionary! {
        "Type"=>"Annot","Subtype"=>"Ink","Rect"=>numbers(rect),"F"=>4,
        "NM"=>text_string(&format!("redline-{}-{}",sheet.number,mark.id)),
        "T"=>text_string("Redline"),"Contents"=>text_string(&format!("#{}  {text}",mark.id)),
        "C"=>numbers([r,g,b]),"CA"=>alpha,"BS"=>dictionary!{"W"=>mark.width,"S"=>"S"},
        "AP"=>dictionary!{"N"=>form},"InkList"=>Object::Array(ink)
    }))
}

pub fn annotated_pdf(plan: &Plan, board: &Board) -> Result<Vec<u8>, String> {
    if !plan.is_pdf() {
        return Err("Expected a PDF plan.".into());
    }
    let mut doc = Document::load_mem(&plan.source).map_err(|e| e.to_string())?;
    if doc.is_encrypted() {
        return Err("The source PDF is encrypted.".into());
    }
    let pages = doc.get_pages();
    if pages.len() != plan.sheets.len() {
        return Err("PDF page trees disagree.".into());
    }
    for layer in board.layers.iter().filter(|l| !l.marks.is_empty()) {
        let sheet = &plan.sheets[layer.page - 1];
        let page_id = *pages
            .get(&(layer.page as u32))
            .ok_or("Cannot locate PDF page")?;
        let page = doc.get_dictionary(page_id).map_err(|e| e.to_string())?;
        let mut entries = match page.get(b"Annots") {
            Err(_) | Ok(Object::Null) => vec![],
            Ok(value) => doc
                .dereference(value)
                .and_then(|(_, v)| v.as_array())
                .map_err(|e| e.to_string())?
                .clone(),
        };
        entries.extend(
            layer
                .marks
                .iter()
                .map(|mark| annotation(&mut doc, sheet, mark)),
        );
        doc.get_dictionary_mut(page_id)
            .map_err(|e| e.to_string())?
            .set("Annots", entries);
    }
    let mut data = vec![];
    doc.save_to(&mut data).map_err(|e| e.to_string())?;
    Ok(data)
}
