use super::*;
use crate::{document::Region, review::Timeline, view::View};
use rune::{Env, Key, KeyEvent, Runtime, WheelEvent};
use rune_media::FakeMicrophone;
use std::{io::Read, thread, time::Instant};
use tempfile::TempDir;
use zip::ZipArchive;

fn viewer() -> (Runtime<State>, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let doc = Workspace::load(None, None, None).unwrap();
    let state = State::new(
        doc,
        dir.path().join("reviews"),
        Some(dir.path().join("drafts")),
    );
    let mut rt = Runtime::new(
        state,
        ui::view,
        DEFAULT_SIZE,
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.poll = Some(poll);
    rt.on_key = Some(edit::on_key);
    rt.frame(0.);
    (rt, dir)
}

fn key(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Default::default(),
    });
    rt.frame(0.01);
}
fn draw(rt: &mut Runtime<State>) {
    let (x, y) = rt.find("sheet").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 40., y + 25.);
    rt.pointer_up(x + 90., y + 61.);
    rt.frame(0.05);
}
fn settle(rt: &mut Runtime<State>) {
    let start = Instant::now();
    while rt.state.busy() {
        assert!(
            start.elapsed() < Duration::from_secs(90),
            "Worker timed out"
        );
        thread::sleep(Duration::from_millis(10));
        rt.frame(0.03);
    }
    if let Dialog::Error(e) = &rt.state.dialog {
        panic!("{e}");
    }
}
fn file(zip: &mut ZipArchive<fs::File>, name: &str) -> Vec<u8> {
    let mut bytes = vec![];
    zip.by_name(name).unwrap().read_to_end(&mut bytes).unwrap();
    bytes
}

#[test]
fn accepts_labeled_pdf_and_reads_titles() {
    let plan = Plan::load(EXAMPLE.to_vec()).unwrap();
    assert_eq!(plan.sheets.len(), 15);
    let p = &plan.sheets[2];
    assert_eq!(p.label, "A-101");
    assert_eq!(p.title.as_deref(), Some("First floor plan"));
    assert_eq!(p.size, [2592., 1728.]);
    assert_eq!(plan.sheets[13].label, "E-101");
    assert_eq!(plan.source.as_ref(), EXAMPLE);
    assert!(Plan::load(b"%PDF-1.7\ntruncated".to_vec()).is_err());
    assert!(Plan::load(vec![]).is_err());
    assert!(Plan::load(b"not a plan".to_vec()).is_err());
}

#[test]
fn unlabelled_tsdraft_plot_uses_title_blocks() {
    let mut doc = lopdf::Document::load_mem(EXAMPLE).unwrap();
    let catalog = doc.catalog_mut().unwrap();
    catalog.remove(b"Outlines");
    catalog.remove(b"PageLabels");
    let mut raw = vec![];
    doc.save_to(&mut raw).unwrap();
    let plain = Plan::load(raw).unwrap();
    let with_labels = Plan::load(EXAMPLE.to_vec()).unwrap();
    for (a, b) in plain.sheets.iter().zip(&with_labels.sheets) {
        assert_eq!(a.label, b.label, "{a:?}");
    }
    assert_eq!(plain.sheets[2].title.as_deref(), Some("FIRST FLOOR PLAN"));
    assert_eq!(
        plain.sheets[13].title.as_deref(),
        Some("POWER AND LIGHTING PLANS")
    );
}

#[test]
fn wheel_anchor_survives_first_detail_tile() {
    let (mut rt, _dir) = viewer();
    rt.set_viewport((1280., 840.), 1.);
    rt.settle_all();
    rt.frame(0.05);
    let (x, y) = rt.find("sheet").unwrap();
    let at = [rt.state.area[0] * 0.5 - 151., rt.state.area[1] * 0.5 - 52.];
    let before = rt.state.projection().sheet(at);
    assert!(rt.state.doc.raster.detail(2).is_none());
    for i in 0..46 {
        rt.wheel_event(WheelEvent::new(0., 24.).at(x - 151., y - 52.));
        rt.frame(0.04);
        // Force the first tile to arrive within the gesture.
        if i == 9 {
            let start = Instant::now();
            while rt.state.doc.raster.detail(2).is_none() {
                assert!(start.elapsed() < Duration::from_secs(30));
                thread::sleep(Duration::from_millis(5));
                rt.frame(0.01);
            }
        }
        let after = rt.state.projection().sheet(at);
        assert!(
            ink::distance(before, after) < 0.01,
            "step {i}: {before:?} -> {after:?}"
        );
    }
    assert_eq!(rt.state.doc.board.page().view.zoom, 64.);
}

#[test]
fn drawing_and_navigation_preserve_sheet_coordinates() {
    let (mut rt, _dir) = viewer();
    assert_eq!(rt.state.page(), 3);
    draw(&mut rt);
    let p = rt.state.doc.board.page().marks[0].points[0];
    assert!(ink::distance(p, [1296., 864.]) < 0.1, "{p:?}");
    let (x, y) = rt.find("sheet").unwrap();
    rt.secondary_down(x, y);
    rt.pointer_move(x + 90., y - 40.);
    rt.secondary_up(x + 90., y - 40.);
    rt.frame(0.1);
    assert!(rt.state.doc.board.page().view.center[0] < 1200.);
    rt.wheel_event(WheelEvent::new(0., 60.).at(x, y));
    rt.frame(0.1);
    let zoomed = rt.state.doc.board.page().view;
    assert!(zoomed.zoom > 1.);
    assert_eq!(rt.state.doc.board.page().marks[0].points[0], p);
    rt.click("next");
    rt.frame(0.01);
    assert_eq!(rt.state.page(), 4);
    assert!(rt.state.doc.board.page().marks.is_empty());
    assert_eq!(rt.state.doc.board.page().view.zoom, 1.);
    rt.click("tool-A");
    draw(&mut rt);
    assert_eq!(rt.state.doc.board.page().marks[0].tool, Tool::Arrow);
    rt.click("prev");
    rt.frame(0.1);
    assert_eq!(rt.state.doc.board.page().view, zoomed);
    rt.click("fit");
    assert_eq!(rt.state.doc.board.page().view, View::fit(rt.state.paper()));
    rt.click("undo");
    assert_eq!(rt.state.doc.board.count(), 1);
    assert!(rt.state.doc.board.page().marks.is_empty());
    rt.click("redo");
    assert_eq!(rt.state.doc.board.count(), 2);
    rt.click("tool-E");
    rt.click("sheet");
    assert!(rt.state.doc.board.page().marks.is_empty());
    rt.click("undo");
    assert_eq!(rt.state.doc.board.page().marks[0].points[0], p);
}

#[test]
fn cloud_scallops_tighten_on_zoom_and_stay_tight_in_the_pdf() {
    let (mut rt, dir) = viewer();
    rt.click("tool-C");
    draw(&mut rt);
    let original = rt.state.doc.board.page().marks[0].clone();
    let fit = rt.state.projection();
    let full = original.geometry(Some(fit));
    let crest = |path: &[Point]| *path.iter().min_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
    let outset = |mark: &Mark, p: Projection| {
        (mark.bounds()[1] - crest(&mark.geometry(Some(p)).paths[0])[1]) * p.scale
    };

    rt.state.zoom_center(4.);
    rt.frame(0.05);
    let zoomed = rt.state.projection();
    let detail = original.geometry(Some(zoomed));
    assert!(detail.paths[0].len() > full.paths[0].len() * 4);
    assert!((detail.width * zoomed.scale - full.width * fit.scale).abs() < 0.01);
    assert!(outset(&original, zoomed) < outset(&original, fit));
    assert!(original.hit(crest(&detail.paths[0]), 0., zoomed));
    assert!(!original.hit(crest(&full.paths[0]), 6., zoomed));
    assert_eq!(rt.state.doc.board.page().marks[0], original);

    // The same screen drag made at 400% gets finer scallops even after fitting the sheet.
    draw(&mut rt);
    let small = rt.state.doc.board.page().marks[1].clone();
    let drawn = small.geometry(Some(zoomed));
    assert!(drawn.paths[0].len() > full.paths[0].len());
    assert!(outset(&small, zoomed) < 5.);
    assert_eq!(drawn.paths[0].first(), drawn.paths[0].last());
    rt.click("fit");
    assert_eq!(small.geometry(Some(fit)).paths, drawn.paths);
    let saved = draft::read(&dir.path().join("drafts"), &rt.state.doc.plan)
        .unwrap()
        .unwrap();
    assert_eq!(saved.page().marks[1].geometry(None).paths, drawn.paths);
    let bytes = annotate::annotated_pdf(&rt.state.doc.plan, &rt.state.doc.board).unwrap();
    let doc = lopdf::Document::load_mem(&bytes).unwrap();
    let page = doc.get_pages()[&3];
    let annotations = doc.get_page_annotations(page).unwrap();
    let ink = annotations
        .last()
        .unwrap()
        .get(b"InkList")
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(ink[0].as_array().unwrap().len(), 2 * drawn.paths[0].len());
}

#[test]
fn long_cloud_at_max_zoom_culls_hidden_arcs_without_joining_across_the_sheet() {
    let size = [1000., 700.];
    let view = View {
        center: [500., 350.],
        zoom: 64.,
    }
    .project(size, size);
    let cloud = Mark {
        id: 1,
        tool: Tool::Cloud,
        rgb: COLORS[0],
        width: 3.,
        cloud_zoom: Some(1.),
        points: vec![[940., 353.], [60., 347.]],
        note: String::new(),
    };
    let ink = cloud.geometry(Some(view));
    assert_eq!(ink.paths.len(), 2);
    for path in ink.paths {
        for point in path {
            let [x, y] = view.screen(point);
            assert!((-40. ..size[0] + 40.).contains(&x));
            let outset = (y - size[1] / 2.).abs() - 3. * view.scale;
            assert!((0. ..5.).contains(&outset));
        }
    }
    assert!(!cloud.hit([500., 350.], 6., view));
}

#[test]
fn find_sheet_and_attach_feedback_to_the_arrow_itself() {
    let (mut rt, _dir) = viewer();
    key(&mut rt, Key::Command('g'));
    rt.paste("floor plan");
    rt.frame(0.05);
    assert_eq!(rt.state.sheet_matches(), vec![3, 4]);
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.page(), 4);
    rt.click("tool-A");
    draw(&mut rt);
    rt.click("tool-N");
    let (x, y) = rt.find("sheet").unwrap();
    rt.pointer_down(x + 90., y + 61.);
    rt.pointer_up(x + 90., y + 61.);
    rt.frame(0.05);
    rt.paste("Verify clear width");
    rt.frame(0.05);
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.doc.board.count(), 1);
    let mark = &rt.state.doc.board.page().marks[0];
    assert_eq!(mark.tool, Tool::Arrow);
    assert_eq!(mark.note, "Verify clear width");
    rt.click("marks-tab");
    rt.click("edit-1");
    rt.frame(0.05);
    key(&mut rt, Key::Command('a'));
    key(&mut rt, Key::Backspace);
    rt.click("save-note");
    assert!(rt.state.doc.board.page().marks[0].note.is_empty());
    rt.click("undo");
    assert_eq!(
        rt.state.doc.board.page().marks[0].note,
        "Verify clear width"
    );
    rt.click("jump");
    rt.paste("A101");
    rt.frame(0.05);
    rt.click("match-3");
    assert_eq!(rt.state.page(), 3);
    rt.click("export");
    settle(&mut rt);
    let file_path = &rt.state.delivery.as_ref().unwrap().path;
    let mut zip = ZipArchive::new(fs::File::open(file_path).unwrap()).unwrap();
    let guide = String::from_utf8(file(&mut zip, "START-HERE.md")).unwrap();
    assert!(
        guide
            .lines()
            .any(|l| l.contains("#1 Arrow") && l.contains("Verify clear width"))
    );
    let [x, y] = rt.state.doc.board.layers[3].marks[0].points[1];
    assert!(guide.contains(&format!(
        "{:.1}% across, {:.1}% down",
        x / 2592. * 100.,
        y / 1728. * 100.
    )));
    let pdf = lopdf::Document::load_mem(&file(&mut zip, "marked.pdf")).unwrap();
    let notes = pdf.get_page_annotations(pdf.get_pages()[&4]).unwrap();
    let comment = notes
        .last()
        .unwrap()
        .get(b"Contents")
        .unwrap()
        .as_str()
        .unwrap();
    assert_eq!(comment, b"#1  Verify clear width");
}

#[test]
fn keyboard_note_edit_jump_and_silent_handoff() {
    let (mut rt, dir) = viewer();
    key(&mut rt, Key::Text("n".into()));
    assert_eq!(rt.state.tool, Tool::Note);
    rt.click("sheet");
    rt.frame(0.01);
    rt.paste("Check sill height — 42″".to_string());
    rt.frame(0.01);
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.doc.board.count(), 1);
    rt.click("marks-tab");
    rt.frame(0.1);
    rt.click("edit-1");
    rt.frame(0.01);
    rt.paste(" AFF");
    rt.frame(0.01);
    rt.click("save-note");
    assert_eq!(
        rt.state.doc.board.page().marks[0].note,
        "Check sill height — 42″ AFF"
    );
    rt.click("undo");
    assert_eq!(
        rt.state.doc.board.page().marks[0].note,
        "Check sill height — 42″"
    );
    rt.click("redo");
    rt.click("jump");
    rt.frame(0.01);
    rt.paste("e-101");
    rt.frame(0.01);
    rt.click("go");
    assert_eq!(rt.state.page(), 14);
    rt.click("sidebar");
    assert!(!rt.state.sidebar);
    rt.click("tool-C");
    draw(&mut rt);
    rt.click("export");
    settle(&mut rt);
    let delivery = rt.state.delivery.as_ref().unwrap();
    assert!(!delivery.video && delivery.warning.is_none());
    assert_eq!(fs::read_dir(&rt.state.output).unwrap().count(), 1);
    let mut zip = ZipArchive::new(fs::File::open(&delivery.path).unwrap()).unwrap();
    assert_eq!(zip.len(), 4);
    assert_eq!(file(&mut zip, "source.pdf"), EXAMPLE);
    let guide = String::from_utf8(file(&mut zip, "START-HERE.md")).unwrap();
    assert!(guide.contains("Page 3 · A-101") && guide.contains("Page 14 · E-101"));
    assert!(guide.contains("Check sill height — 42″ AFF"));
    let info: serde_json::Value = serde_json::from_slice(&file(&mut zip, "review.json")).unwrap();
    assert!(info["recording"].is_null());
    assert_eq!(info["source_sha256"], rt.state.doc.plan.hash);
    assert_eq!(
        info["final_state"]["layers"][13]["marks"][0]["tool"],
        "cloud"
    );
    let marked = Plan::load(file(&mut zip, "marked.pdf")).unwrap();
    assert_eq!(marked.sheets.len(), 15);
    let restored = draft::read(&dir.path().join("drafts"), &rt.state.doc.plan)
        .unwrap()
        .unwrap();
    assert_eq!(restored, rt.state.doc.board);
    assert!(
        draft::read(&dir.path().join("drafts"), &marked)
            .unwrap()
            .is_none()
    );
    rt.click("prompt");
    assert!(rt.state.copied);
}

fn drop_plan(rt: &mut Runtime<State>, path: PathBuf) {
    // Let Rune finish the previous gesture/modal, then dispatch drag-enter and
    // drop on separate frames as a native file manager does.
    rt.settle_all();
    rt.frame(0.05);
    let at = rt.find("sheet");
    rt.drag_files(vec![path.clone()], at);
    rt.frame(0.05);
    rt.drop_files(vec![path], at);
    for _ in 0..4 {
        rt.frame(0.025);
    }
}

#[test]
fn native_drop_bad_input_does_not_replace_active_document() {
    let (mut rt, dir) = viewer();
    draw(&mut rt);
    let path = dir.path().join("bad.pdf");
    fs::write(&path, b"%PDF-not a document").unwrap();
    drop_plan(&mut rt, path);
    let start = Instant::now();
    while rt.state.loading.is_some() {
        assert!(start.elapsed() < Duration::from_secs(30));
        thread::sleep(Duration::from_millis(10));
        rt.frame(0.01);
    }
    assert!(
        matches!(rt.state.dialog, Dialog::Error(_)),
        "Current doc {}",
        rt.state.doc.name
    );
    assert_eq!(rt.state.doc.board.count(), 1);
    rt.click("ok");
    drop_plan(&mut rt, PathBuf::from("assets/studio.svg"));
    settle(&mut rt);
    assert_eq!(rt.state.doc.name, "studio.svg");
    assert_eq!(rt.state.doc.board.count(), 0);
    draw(&mut rt);
    rt.click("export");
    settle(&mut rt);
    let mut zip =
        ZipArchive::new(fs::File::open(&rt.state.delivery.as_ref().unwrap().path).unwrap())
            .unwrap();
    assert_eq!(
        file(&mut zip, "sheet.svg"),
        include_bytes!("../assets/studio.svg")
    );
    assert!(file(&mut zip, "previews/page-001.png").starts_with(b"\x89PNG"));
}

#[test]
fn studio_sheet_has_visible_text_in_the_title_block() {
    let plan = Plan::load(include_bytes!("../assets/studio.svg").to_vec()).unwrap();
    let pix = plan
        .render(0, Region::fit(plan.sheets[0].size, 2560))
        .unwrap();
    let ink = (1240..1320).any(|y| (2220..2450).any(|x| pix.pixel(x, y).unwrap().red() < 150));
    assert!(
        ink,
        "E-101 missing from the title block. Check the installed fonts."
    );
}

#[test]
fn compact_controls_stay_inside_the_window() {
    let (mut rt, _dir) = viewer();
    for (w, h) in [(800., 520.), (980., 665.), (1200., 680.), (1920., 1080.)] {
        rt.set_viewport((w, h), 1.);
        for _ in 0..20 {
            rt.frame(0.05);
        }
        for k in [
            "sidebar", "tool-H", "tool-C", "width-2", "fit", "record", "export", "settings",
            "help", "next",
        ] {
            let (x, y) = rt.find(k).unwrap();
            assert!(
                x >= 12. && x + 12. <= w && y >= 12. && y + 12. <= h,
                "{k} at {x},{y} for {w}x{h}"
            );
        }
        let [viewport_w, viewport_h] = rt.state.area;
        assert!(
            viewport_w > w * 0.69 && viewport_h > h * 0.6,
            "{viewport_w} {viewport_h}"
        );
    }
}

#[test]
fn denied_mic_preserves_marks_and_does_not_claim_success() {
    let (mut rt, _dir) = viewer();
    draw(&mut rt);
    FakeMicrophone::silence()
        .permission(rune_media::MicPermission::Denied)
        .install();
    rt.state.encoder_checked = true;
    rt.click("record");
    rt.frame(0.1);
    assert!(rt.state.session.is_none());
    assert!(
        matches!(rt.state.dialog, Dialog::Error(_)),
        "Current doc {}",
        rt.state.doc.name
    );
    assert!(rt.state.delivery.is_none() && rt.state.export.is_none());
    assert_eq!(rt.state.doc.board.count(), 1);
    assert!(
        draft::read(rt.state.drafts.as_deref().unwrap(), &rt.state.doc.plan)
            .unwrap()
            .is_some()
    );
}

#[test]
fn failed_autosave_protects_new_edits_even_after_prior_export() {
    let (mut rt, dir) = viewer();
    draw(&mut rt);
    rt.click("export");
    settle(&mut rt);
    let previous = rt.state.delivery.as_ref().unwrap().path.clone();
    rt.click("close-panel");
    let invalid = dir.path().join("read-only");
    fs::write(&invalid, "file in the way").unwrap();
    rt.state.drafts = Some(invalid);
    draw(&mut rt);
    assert_eq!(rt.state.doc.board.count(), 2);
    assert!(matches!(rt.state.dialog, Dialog::Error(_)));
    rt.click("ok");
    assert_eq!(rt.state.request_close(), CloseResponse::Defer);
    rt.frame(0.05);
    assert!(rt.state.dialog == Dialog::Unsaved);
    rt.click("save-review");
    settle(&mut rt);
    let saved = rt.state.delivery.as_ref().unwrap();
    assert_eq!(saved.count, 2);
    assert_ne!(previous, saved.path);
    assert!(previous.exists());
    assert_eq!(rt.state.request_close(), CloseResponse::Close);
}

#[test]
fn progress_shows_while_the_export_snapshot_is_locked() {
    let (mut rt, _dir) = viewer();
    draw(&mut rt);
    let undo = rt.find("undo").unwrap();
    let (send, recv) = mpsc::channel();
    rt.state.export = Some(recv);
    for p in [0, 1, 32, 75] {
        send.send(recording::Update::Encoding(p)).unwrap();
    }
    rt.frame(0.05);
    assert_eq!(rt.state.encoding, Some(75));
    rt.pointer_down(undo.0, undo.1);
    rt.pointer_up(undo.0, undo.1);
    rt.frame(0.05);
    assert_eq!(rt.state.doc.board.count(), 1);
    drop(send);
    rt.frame(0.05);
    assert!(matches!(rt.state.dialog, Dialog::Error(_)));
    assert!(rt.state.encoding.is_none());
    assert!(!rt.state.busy());
    rt.click("ok");
    rt.click("undo");
    assert_eq!(rt.state.doc.board.count(), 0);
}

#[test]
#[ignore = "requires FFmpeg with libx264 and AAC"]
fn interrupted_mic_and_unavailable_destination_can_be_retried() {
    let (mut rt, dir) = viewer();
    FakeMicrophone::sine(440., 0.35).unplug_after(0.6).install();
    draw(&mut rt);
    rt.click("record");
    rt.frame(0.25);
    rt.frame(0.65);
    rt.frame(0.05);
    assert!(matches!(rt.state.dialog, Dialog::Error(_)));
    rt.click("ok");
    rt.frame(0.1);
    assert!(rt.state.dialog == Dialog::None);
    let folder = rt.state.output.clone();
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    rt.state.output = dir.path().join("blocked");
    fs::write(&rt.state.output, "occupied").unwrap();
    rt.click("record");
    let start = Instant::now();
    while rt.state.busy() {
        assert!(start.elapsed() < Duration::from_secs(30));
        thread::sleep(Duration::from_millis(10));
        rt.frame(0.03);
    }
    assert!(matches!(rt.state.dialog, Dialog::Error(_)));
    assert!(rt.state.session.is_none() && rt.state.delivery.is_none());
    let take = rt.state.take.as_ref().unwrap();
    let recovery = take.dir.clone();
    assert!((590..=610).contains(&take.timeline.duration_ms));
    for item in ["voice.wav", "timeline.json", "source.pdf", "review.json"] {
        assert!(recovery.join(item).is_file(), "missing {item}");
    }
    rt.click("ok");
    rt.state.output = folder.clone();
    rt.click("export");
    settle(&mut rt);
    let delivery = rt.state.delivery.as_ref().unwrap();
    assert!(delivery.video && delivery.path.is_file());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    assert!(recovery.join("review.mp4").is_file());
    assert_eq!(fs::read_dir(&recovery).unwrap().count(), 1);
    rt.state.on_close();
    assert!(!recovery.exists());
}

#[test]
fn concurrent_plan_load_render_and_close() {
    let start = Arc::new(std::sync::Barrier::new(5));
    let handles: Vec<_> = (0..5)
        .map(|n| {
            let gate = start.clone();
            thread::spawn(move || {
                gate.wait();
                let doc = Plan::load(EXAMPLE.to_vec()).unwrap();
                for i in n..n + 3 {
                    let region = Region::fit(doc.sheets[i].size, 360);
                    let pix = doc.render(i, region).unwrap();
                    assert!(pix.pixels().iter().any(|p| p.red() < 210));
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
}

fn rotated_fixture() -> Vec<u8> {
    use lopdf::{Document, Object, dictionary};
    let mut pdf = Document::with_version("1.7");
    let root = pdf.new_object_id();
    let mut pages = vec![];
    for angle in [0, 90, 180, 270] {
        let original = pdf.add_object(dictionary! {
            "Type"=>"Annot","Subtype"=>"Text",
            "Rect"=>vec![75.into(),160.into(),90.into(),175.into()],
            "Contents"=>Object::string_literal("Existing comment")
        });
        let annotations = pdf.add_object(vec![Object::Reference(original)]);
        let page = pdf.add_object(dictionary! {
            "Type"=>"Page","Parent"=>root,"Rotate"=>angle,
            "MediaBox"=>vec![0.into(),0.into(),600.into(),800.into()],
            "CropBox"=>vec![50.into(),100.into(),550.into(),700.into()],
            "Resources"=>dictionary!{},"Annots"=>annotations
        });
        pages.push(Object::Reference(page));
    }
    pdf.objects.insert(
        root,
        Object::Dictionary(dictionary! {"Type"=>"Pages","Count"=>4,"Kids"=>pages}),
    );
    let catalog = pdf.add_object(dictionary! {"Type"=>"Catalog","Pages"=>root});
    pdf.trailer.set("Root", catalog);
    let mut data = vec![];
    pdf.save_to(&mut data).unwrap();
    data
}

#[test]
fn pdf_ink_round_trips_cropped_rotated_pages_and_preserves_comments() {
    let plan = Plan::load(rotated_fixture()).unwrap();
    let mut board = Board::new(&plan.sheets);
    for layer in &mut board.layers {
        layer.marks.push(Mark {
            id: layer.page as u64,
            tool: Tool::Pen,
            rgb: COLORS[0],
            width: 8.,
            cloud_zoom: None,
            points: vec![[100., 210.], [220., 210.]],
            note: "Verify 3½″".into(),
        });
    }
    let marked = annotate::annotated_pdf(&plan, &board).unwrap();
    let doc = lopdf::Document::load_mem(&marked).unwrap();
    for page in doc.get_pages().values() {
        let annots = doc.get_page_annotations(*page).unwrap();
        assert_eq!(annots.len(), 2);
        assert_eq!(
            annots[0].get(b"Contents").unwrap().as_str().unwrap(),
            b"Existing comment"
        );
        assert_eq!(
            annots[1].get(b"Subtype").unwrap().as_name().unwrap(),
            b"Ink"
        );
    }
    let rendered = Plan::load(marked).unwrap();
    for (i, sheet) in rendered.sheets.iter().enumerate() {
        assert_eq!(
            sheet.size,
            if i % 2 == 0 {
                [500., 600.]
            } else {
                [600., 500.]
            }
        );
        let full = sheet.size.map(|v| v as u32 * 50);
        let region = Region {
            full,
            origin: [7800, 10200],
            size: [400, 600],
        };
        let zoom = rendered.render(i, region).unwrap();
        let before = plan.render(i, region).unwrap();
        assert_eq!(before.pixel(200, 300).unwrap().green(), 255);
        let px = zoom.pixel(200, 300).unwrap();
        assert!(
            px.red() > 200 && px.green() < 65,
            "rotation {i}, color {px:?}"
        );
        assert_eq!(zoom.pixel(200, 599).unwrap().green(), 255);
    }
}

#[test]
fn malformed_draft_never_reaches_canvas() {
    let root = tempfile::tempdir().unwrap();
    let plan = Plan::load(EXAMPLE.to_vec()).unwrap();
    let mut doc = Board::new(&plan.sheets);
    doc.active_page = 0;
    draft::save(root.path(), &plan, &doc).unwrap();
    assert!(draft::read(root.path(), &plan).is_err());
    doc.active_page = 1;
    doc.layers[0].marks.push(Mark {
        id: 1,
        tool: Tool::Pen,
        rgb: COLORS[0],
        width: 1.,
        cloud_zoom: None,
        points: vec![],
        note: String::new(),
    });
    draft::save(root.path(), &plan, &doc).unwrap();
    assert!(draft::read(root.path(), &plan).is_err());
}

#[test]
#[ignore = "requires FFmpeg with libx264 and AAC plus ffprobe"]
fn narrated_review() {
    let (mut rt, _dir) = viewer();
    match std::env::var_os("REDLINE_TEST_WAV") {
        Some(path) => FakeMicrophone::wav(path),
        None => FakeMicrophone::sine(440., 0.25),
    }
    .install();
    draw(&mut rt);
    rt.click("record");
    rt.frame(0.25);
    assert!(rt.state.session.is_some());
    let (x, y) = rt.find("sheet").unwrap();
    let (x, y) = (x - 121., y - 80.);
    for i in 0..=40 {
        let angle = i as f32 * std::f32::consts::TAU / 40.;
        let p = (x + 36. * angle.cos(), y + 29. * angle.sin());
        match i {
            0 => rt.pointer_down(p.0, p.1),
            40 => rt.pointer_up(p.0, p.1),
            _ => rt.pointer_move(p.0, p.1),
        }
        rt.frame(0.025);
    }
    rt.click("undo");
    rt.frame(0.25);
    rt.click("pause");
    let before = rt.state.session.as_ref().unwrap().mic.elapsed();
    rt.frame(2.);
    assert_eq!(before, rt.state.session.as_ref().unwrap().mic.elapsed());
    rt.click("pause");
    rt.click("next");
    rt.frame(0.3);
    rt.wheel_event(WheelEvent::new(0., 240.).at(x, y));
    rt.frame(0.25);
    rt.click("tool-C");
    draw(&mut rt);
    rt.click("sidebar");
    rt.frame(0.3);
    let aspect = rt.state.area[0] / rt.state.area[1];
    rt.set_viewport((990., 600.), 1.);
    rt.frame(0.4);
    assert!((aspect - rt.state.area[0] / rt.state.area[1]).abs() < 0.005);
    rt.frame(1.);
    rt.click("record");
    settle(&mut rt);
    let delivery = rt.state.delivery.as_ref().unwrap();
    assert!(delivery.video && delivery.warning.is_none());
    let mut zip = ZipArchive::new(fs::File::open(&delivery.path).unwrap()).unwrap();
    assert_eq!(zip.len(), 6);
    assert_eq!(file(&mut zip, "source.pdf"), EXAMPLE);
    let guide = String::from_utf8(file(&mut zip, "START-HERE.md")).unwrap();
    assert!(
        guide.contains("At start") && guide.contains("page 4 · A-102") && !guide.contains("#2 Pen")
    );
    let timeline: Timeline = serde_json::from_slice(&file(&mut zip, "timeline.json")).unwrap();
    assert!(timeline.events.len() >= 44);
    assert!(timeline.events.windows(2).all(|e| e[0].ms <= e[1].ms));
    assert!(
        (3600..=4400).contains(&timeline.duration_ms),
        "{}",
        timeline.duration_ms
    );
    assert!(
        timeline
            .events
            .iter()
            .any(|e| matches!(e.change, Change::View(_)))
    );
    let mut replay = timeline.initial.clone();
    for event in &timeline.events {
        replay.apply(event.page, &event.change);
    }
    assert_eq!(replay, rt.state.doc.board);
    let movie = rt.state.output.join("check.mp4");
    fs::write(&movie, file(&mut zip, "review.mp4")).unwrap();
    let probe = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-of", "json", "-show_streams"])
        .arg(&movie)
        .output()
        .unwrap();
    assert!(probe.status.success());
    let info: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
    let streams = info["streams"].as_array().unwrap();
    assert_eq!(streams.len(), 2);
    assert_eq!(streams[0]["codec_name"], "h264");
    assert_eq!(streams[1]["codec_name"], "aac");
    assert_eq!(streams[0]["width"], timeline.viewport[0]);
    assert_eq!(streams[0]["height"], timeline.viewport[1]);
    for track in streams {
        let duration = track["duration"].as_str().unwrap().parse::<f64>().unwrap();
        assert!((duration - timeline.duration_ms as f64 / 1000.).abs() < 0.055);
    }
    rt.click("close-panel");
    rt.click("sidebar");
    rt.click("marks-tab");
    rt.click("edit-1");
    rt.frame(0.05);
    rt.paste("Final written clarification");
    rt.frame(0.05);
    key(&mut rt, Key::Enter);
    rt.click("tool-R");
    draw(&mut rt);
    rt.click("export");
    settle(&mut rt);
    let mut updated =
        ZipArchive::new(fs::File::open(&rt.state.delivery.as_ref().unwrap().path).unwrap())
            .unwrap();
    assert_eq!(
        file(&mut updated, "review.mp4"),
        file(&mut zip, "review.mp4")
    );
    let updated_guide = String::from_utf8(file(&mut updated, "START-HERE.md")).unwrap();
    assert!(updated_guide.contains("After recording"));
    assert!(
        updated_guide
            .contains("Note added or changed after recording — Final written clarification")
    );
}
