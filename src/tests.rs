use super::*;
use crate::{
    document::Region,
    review::{Change, Timeline},
    view::View,
};
use rune::{Env, Key, KeyEvent, PointerButton, Runtime, WheelEvent};
use rune_media::FakeMicrophone;
use std::{io::Read, thread, time::Instant};
use tempfile::TempDir;
use zip::ZipArchive;

const EXAMPLE: &[u8] = include_bytes!("../assets/calloway.pdf");

fn runtime(state: State) -> Runtime<State> {
    let mut rt = app(state).headless_runtime(
        DEFAULT_SIZE,
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    rt
}

fn viewer() -> (Runtime<State>, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let doc = Workspace::load(Path::new("assets/calloway.pdf"), None, Some(3)).unwrap();
    let state = State::new(
        Some(doc),
        dir.path().join("reviews"),
        Some(dir.path().join("drafts")),
    );
    (runtime(state), dir)
}

fn key(rt: &mut Runtime<State>, key: Key) {
    chord(rt, key, rune::Mods::NONE);
}
fn draw(rt: &mut Runtime<State>) {
    let (x, y) = rt.find("sheet").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 40., y + 25.);
    rt.pointer_up(x + 90., y + 61.);
    rt.frame(0.05);
}
fn wait_for_worker(rt: &mut Runtime<State>) {
    let start = Instant::now();
    while rt.state.busy() {
        assert!(
            start.elapsed() < Duration::from_secs(90),
            "Worker timed out"
        );
        thread::sleep(Duration::from_millis(10));
        rt.frame(0.03);
    }
}
fn settle(rt: &mut Runtime<State>) {
    wait_for_worker(rt);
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
    rt.frame(0.); // Rune delivers the resized viewport to on_layout_tx on the next frame.
    let (x, y) = rt.find("sheet").unwrap();
    let at = [rt.state.area[0] * 0.5 - 151., rt.state.area[1] * 0.5 - 52.];
    let before = rt.state.projection().sheet(at);
    assert!(rt.state.doc.raster.detail(2).is_none());
    for i in 0..46 {
        rt.wheel_event(
            WheelEvent::new(0., 24.)
                .mods(rune::Mods::CTRL)
                .at(x - 151., y - 52.),
        );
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
        if let Some((region, _)) = rt.state.doc.raster.detail(2) {
            let [x, y, ..] = rt.presented("sheet").unwrap().0;
            let [dx, dy, dw, dh] = rt.state.projection().place(region);
            let actual = rt.presented("detail").unwrap().0;
            let expected = [x + dx, y + dy, dw, dh];
            for (a, b) in actual.into_iter().zip(expected) {
                assert!((a - b).abs() <= 1., "step {i}: {actual:?} vs {expected:?}");
            }
        }
    }
    assert_eq!(rt.state.doc.board.page().view.zoom, 64.);
}

#[test]
fn middle_drag_pans_without_interrupting_the_pen() {
    let (mut rt, _dir) = viewer();
    draw(&mut rt);
    let mark = rt.state.doc.board.page().marks[0].clone();
    let (x, y) = rt.find("sheet").unwrap();
    rt.wheel_event(
        WheelEvent::new(0., 120.)
            .mods(rune::Mods::CTRL)
            .at(x - 100., y + 50.),
    );
    rt.frame(0.016);
    assert!(rt.state.projection().zoom > 1.);

    // The first pen point is at the paper center. Check the drawn frame before
    // any layout animation has time to settle.
    let check_alignment = |rt: &Runtime<State>| {
        let [left, top, ..] = rt.presented("sheet").unwrap().0;
        let [px, py] = rt.state.projection().screen(mark.points[0]);
        let (cx, cy) = rt.find("paper").unwrap();
        assert!(ink::distance([left + px, top + py], [cx, cy]) < 1.);
    };
    check_alignment(&rt);
    let before = rt.state.projection().screen(mark.points[0]);
    rt.button_down(x, y, PointerButton::Middle);
    rt.pointer_move(x + 75., y - 30.);
    rt.frame(0.016);
    let after = rt.state.projection().screen(mark.points[0]);
    assert!(ink::distance(after, [before[0] + 75., before[1] - 30.]) < 0.01);
    check_alignment(&rt);
    rt.button_up(x + 75., y - 30., PointerButton::Middle);
    rt.frame(0.016);
    assert_eq!(rt.state.doc.board.page().marks, [mark]);
    draw(&mut rt);
    assert_eq!(rt.state.doc.board.page().marks[1].tool, Tool::Pen);
}

#[test]
fn right_pan_and_history_are_local_to_the_sheet() {
    let (mut rt, _dir) = viewer();
    draw(&mut rt);
    let (x, y) = rt.find("sheet").unwrap();
    rt.secondary_down(x, y);
    rt.pointer_move(x + 90., y - 40.);
    rt.secondary_up(x + 90., y - 40.);
    rt.frame(0.1);
    let view = rt.state.doc.board.page().view;
    assert!(view.center[0] < 1200.);
    rt.click("next");
    draw(&mut rt);
    rt.click("prev");
    assert_eq!(rt.state.doc.board.page().view, view);
    rt.click("undo");
    assert_eq!(rt.state.doc.board.count(), 1);
    assert!(rt.state.doc.board.page().marks.is_empty());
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
    assert!(rt.take_copy_request().is_none());
    rt.click("prompt");
    let copy = rt.take_copy_request().unwrap();
    let file_path = &rt.state.delivery.as_ref().unwrap().path;
    assert!(copy.content().text().contains(file_path.to_str().unwrap()));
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
fn multileader_and_prompt_handoff() {
    let (mut rt, dir) = viewer();
    key(&mut rt, Key::Text("n".into()));
    draw(&mut rt);
    rt.paste("Check sill height — 42″ AFF");
    key(&mut rt, Key::Enter);
    let (x, y) = rt.find("sheet").unwrap();
    drag_with(&mut rt, rune::Mods::SHIFT, (x - 50., y), (x - 50., y));
    let leader = &rt.state.doc.board.page().marks[0];
    assert_eq!(leader.points.len(), 3);
    assert_eq!(leader.geometry(None).paths.len(), 5);
    assert!(!leader.lettering().is_empty());
    rt.click("undo");
    assert_eq!(rt.state.doc.board.page().marks[0].points.len(), 2);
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
    rt.click("export-prompt");
    settle(&mut rt);
    let copy = rt.take_copy_request().unwrap();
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
    // Rasterize the PDF appearance beyond the landing, where only text can be red.
    let leader = &rt.state.doc.board.layers[2].marks[0];
    let [x, y] = leader.landing();
    let label = marked
        .render(
            2,
            Region {
                full: [2592, 1728],
                origin: [x as u32 + 10, y as u32 - 24],
                size: [160, 48],
            },
        )
        .unwrap();
    assert!(
        label
            .pixels()
            .iter()
            .filter(|p| p.red() > 180 && p.green() < 100)
            .count()
            > 50
    );
    let restored = draft::read(&dir.path().join("drafts"), &rt.state.doc.plan)
        .unwrap()
        .unwrap();
    assert_eq!(restored, rt.state.doc.board);
    assert!(
        draft::read(&dir.path().join("drafts"), &marked)
            .unwrap()
            .is_none()
    );
    assert!(
        copy.content()
            .text()
            .contains(delivery.path.to_str().unwrap())
    );
    assert!(!copy.content().text().contains("review.mp4"));
    assert_eq!(
        info["final_state"]["layers"][2]["marks"][0]["tool"],
        "mleader"
    );
    assert!(rt.complete_copy(copy.id().unwrap(), Ok(())));
    rt.frame(0.01);
    assert!(rt.state.copied);
}

fn drop_plan(rt: &mut Runtime<State>, path: PathBuf) {
    // Let Rune finish the previous gesture/modal, then dispatch drag-enter and
    // drop on separate frames as a native file manager does.
    rt.settle_all();
    rt.frame(0.05);
    let at = rt.find("sheet").or_else(|| rt.find("window"));
    rt.drag_files(vec![path.clone()], at);
    rt.frame(0.05);
    rt.drop_files(vec![path], at);
    for _ in 0..4 {
        rt.frame(0.025);
    }
}

#[test]
fn starts_empty_and_opens_the_first_dropped_plan() {
    let dir = tempfile::tempdir().unwrap();
    let drafts = dir.path().join("drafts");
    let state = State::new(None, dir.path().join("reviews"), Some(drafts.clone()));
    let mut rt = runtime(state);
    assert!(rt.find("open").is_some());
    assert!(rt.find("sheet").is_none());
    key(&mut rt, Key::Command('s'));
    assert!(matches!(rt.state.request_close(), CloseResponse::Close));
    assert!(!drafts.exists());
    drop_plan(&mut rt, PathBuf::from("assets/studio.svg"));
    settle(&mut rt);
    assert_eq!(rt.state.doc.name, "studio.svg");
    assert!(rt.find("sheet").is_some());
}

#[test]
fn native_drop_bad_input_does_not_replace_active_document() {
    let (mut rt, dir) = viewer();
    draw(&mut rt);
    let path = dir.path().join("bad.pdf");
    fs::write(&path, b"%PDF-not a document").unwrap();
    drop_plan(&mut rt, path);
    wait_for_worker(&mut rt);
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
            "sidebar",
            "tool-H",
            "tool-C",
            "width-2",
            "fit",
            "record",
            "export",
            "export-prompt",
            "settings",
            "help",
            "next",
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
fn recording_setup_failures_preserve_marks_and_allow_retry() {
    let (mut rt, _dir) = viewer();
    draw(&mut rt);
    rt.state
        .encoder_check
        .request((), |()| Err("Missing encoder".into()));
    wait_for_worker(&mut rt);
    assert!(matches!(&rt.state.dialog, Dialog::Error(e) if e == "Missing encoder"));
    assert!(rt.state.session.is_none());
    rt.click("ok");
    FakeMicrophone::silence()
        .permission(rune_media::MicPermission::Denied)
        .install();
    rt.state.encoder_check.request((), |()| Ok(()));
    wait_for_worker(&mut rt);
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
    let (send, recv) = std::sync::mpsc::channel();
    rt.state.export = Some(recording::Export {
        updates: recv,
        copy_prompt: true,
    });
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
    assert!(rt.take_copy_request().is_none());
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
    settle(&mut rt);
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
    wait_for_worker(&mut rt);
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
fn drafts_reject_invalid_geometry_and_upgrade_old_pins() {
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
    let mark = &mut doc.layers[0].marks[0];
    mark.points.push([12., 18.]);
    mark.note = "Check opening".into();
    let old = serde_json::to_string(&doc)
        .unwrap()
        .replace("\"pen\"", "\"note\"");
    fs::write(root.path().join(format!("{}.json", plan.hash)), old).unwrap();
    let restored = draft::read(root.path(), &plan).unwrap().unwrap();
    let leader = &restored.page().marks[0];
    assert_eq!(leader.tool, Tool::MLeader);
    assert_eq!(leader.points[0], [12., 18.]);
    assert_eq!(leader.note, "Check opening");
    assert!(!leader.lettering().is_empty());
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
    settle(&mut rt);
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
    rt.click("tool-V");
    let center = rt.find("sheet").unwrap();
    drag_with(
        &mut rt,
        rune::Mods::NONE,
        center,
        (center.0 + 25., center.1),
    );
    rt.wheel_event(WheelEvent::new(0., -180.).at(x, y));
    rt.frame(0.15);
    assert_eq!(rt.state.visible().len(), 2);
    key(&mut rt, Key::Text(" ".into()));
    let before = rt.state.session.as_ref().unwrap().mic.elapsed();
    rt.frame(2.);
    assert_eq!(before, rt.state.session.as_ref().unwrap().mic.elapsed());
    rt.click("pause");
    rt.click("next");
    rt.frame(0.3);
    rt.wheel_event(WheelEvent::new(0., 240.).mods(rune::Mods::CTRL).at(x, y));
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
    assert!(
        timeline
            .events
            .iter()
            .any(|e| matches!(e.change, Change::Replace(_)))
    );
    let mut replay = timeline.initial.clone();
    for event in &timeline.events {
        replay.apply(event.page, &event.change);
    }
    assert_eq!(replay, rt.state.doc.board);
    let movie = rt.state.output.join("check.mp4");
    fs::write(&movie, file(&mut zip, "review.mp4")).unwrap();
    let ffprobe = std::env::var_os("REDLINE_TEST_FFPROBE").unwrap_or_else(|| "ffprobe".into());
    let probe = std::process::Command::new(ffprobe)
        .args(["-v", "error", "-of", "json", "-show_streams"])
        .arg(&movie)
        .output()
        .unwrap();
    assert!(
        probe.status.success(),
        "{}",
        String::from_utf8_lossy(&probe.stderr)
    );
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

fn chord(rt: &mut Runtime<State>, key: Key, mods: rune::Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(0.02);
}

fn drag_with(rt: &mut Runtime<State>, mods: rune::Mods, (x, y): (f32, f32), (u, v): (f32, f32)) {
    rt.physical_input(rune::PhysicalInput::Modifiers(mods));
    rt.pointer_down(x, y);
    rt.pointer_move(u, v);
    rt.frame(0.016);
    rt.pointer_up(u, v);
    rt.frame(0.016);
    rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods::NONE));
}

#[test]
fn continuous_scroll_draws_on_the_visible_sheet_without_jumping() {
    let (mut rt, _dir) = viewer();
    rt.click("sidebar");
    rt.settle_all();
    rt.frame(0.01);
    let (x, y) = rt.find("sheet").unwrap();
    let h = rt.state.area[1];
    rt.wheel_event(WheelEvent::new(0., -h * 0.32).at(x, y));
    rt.frame(0.016);
    assert_eq!(rt.state.page(), 3);
    assert_eq!(rt.state.projection().zoom, 1.);
    let pages = rt.state.visible();
    assert_eq!(pages.len(), 2);
    let start = Instant::now();
    while rt.state.doc.raster.rendering() {
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(2));
        rt.frame(0.01);
    }
    // Both visible sheets and the next one should be ready without the rail.
    assert!((2..=4).all(|i| rt.state.doc.raster.base(i).is_some()));
    let (i, next) = pages[1];
    assert_eq!(i, 3);
    let at = [rt.state.area[0] * 0.5, h * 0.88];
    let point = next.sheet(at);
    let sy = y + at[1] - h * 0.5;
    drag_with(&mut rt, rune::Mods::NONE, (x, sy), (x + 40., sy + 12.));
    assert_eq!(rt.state.page(), 4);
    assert!(rt.state.doc.board.layers[2].marks.is_empty());
    assert!(ink::distance(rt.state.doc.board.page().marks[0].points[0], point) < 0.01);
    assert!(ink::distance(rt.state.projection().screen(point), at) < 0.01);
    rt.wheel_event(WheelEvent::new(0., 120.).at(x, sy).mods(rune::Mods::CTRL));
    rt.frame(0.016);
    let (i, p) = rt.state.page_at(at).unwrap();
    assert_eq!(i, 3);
    assert!(p.zoom > 1.);
    assert!(ink::distance(p.screen(point), at) < 0.05);
    rt.wheel_event(WheelEvent::new(0., -h * 0.75).at(x, y));
    rt.frame(0.016);
    assert_eq!(rt.state.page(), 4);
    rt.click("continuous");
    assert_eq!(rt.state.visible().len(), 1);
    let zoom = rt.state.projection().zoom;
    rt.wheel_event(WheelEvent::new(0., 60.).at(x, y));
    rt.frame(0.016);
    assert!(rt.state.projection().zoom > zoom);
}

#[test]
fn zoom_during_pan_and_history_restore_the_camera() {
    let (mut rt, _dir) = viewer();
    let (x, y) = rt.find("sheet").unwrap();
    let start = rt.state.doc.board.page().view;
    rt.button_down(x, y, PointerButton::Middle);
    rt.pointer_move(x + 35., y);
    rt.frame(0.016);
    rt.wheel_event(
        WheelEvent::new(0., 120.)
            .at(x + 35., y)
            .mods(rune::Mods::CTRL),
    );
    rt.frame(0.016);
    let zoom = rt.state.projection().zoom;
    assert!(zoom > 1.);
    let before = rt.state.projection().screen(start.center);
    rt.pointer_move(x + 92., y - 10.);
    rt.button_up(x + 92., y - 10., PointerButton::Middle);
    rt.frame(0.016);
    let after = rt.state.projection().screen(start.center);
    assert!(ink::distance([before[0] + 57., before[1] - 10.], after) < 0.05);
    assert_eq!(rt.state.projection().zoom, zoom);
    let view = rt.state.doc.board.page().view;
    chord(&mut rt, Key::PageDown, rune::Mods::SHIFT);
    assert_eq!(rt.state.page(), 4);
    assert!(ink::distance(rt.state.doc.board.page().view.center, view.center) < 0.01);
    assert_eq!(rt.state.projection().zoom, zoom);
    chord(&mut rt, Key::Left, rune::Mods::ALT);
    assert_eq!(rt.state.page(), 3);
    chord(&mut rt, Key::Left, rune::Mods::ALT);
    assert_eq!(rt.state.doc.board.page().view, start);
    chord(&mut rt, Key::Right, rune::Mods::ALT);
    assert_eq!(rt.state.doc.board.page().view, view);
    key(&mut rt, Key::Text("q".into()));
    assert_eq!(rt.state.page(), 4);
    key(&mut rt, Key::Text("q".into()));
    assert_eq!(rt.state.page(), 3);
    for _ in 0..2 {
        rt.button_down(x, y, PointerButton::Middle);
        rt.button_up(x, y, PointerButton::Middle);
        rt.frame(0.04);
    }
    assert_eq!(rt.state.doc.board.page().view, start);
}

#[test]
fn editing_handles_duplicate_delete_and_temporary_erase() {
    use rune::Mods;
    let (mut rt, _dir) = viewer();
    let (x, y) = rt.find("sheet").unwrap();
    rt.click("tool-A");
    drag_with(&mut rt, Mods::SHIFT, (x, y), (x + 100., y + 8.));
    let arrow = rt.state.doc.board.page().marks[0].clone();
    assert_eq!(arrow.points[0][1], arrow.points[1][1]);
    rt.click("tool-V");
    drag_with(&mut rt, Mods::NONE, (x + 45., y), (x + 45., y - 60.));
    let moved = rt.state.doc.board.page().marks[0].clone();
    assert_ne!(arrow.points, moved.points);
    drag_with(
        &mut rt,
        Mods::NONE,
        (x + 100., y - 60.),
        (x + 150., y - 60.),
    );
    let resized = rt.state.doc.board.page().marks[0].clone();
    assert_eq!(moved.points[0], resized.points[0]);
    assert!(resized.points[1][0] > moved.points[1][0]);
    drag_with(&mut rt, Mods::CTRL, (x + 40., y - 60.), (x + 40., y + 60.));
    let both = rt.state.doc.board.page().marks.clone();
    assert_eq!(both.len(), 2);
    assert_ne!(both[0].id, both[1].id);
    key(&mut rt, Key::Delete);
    assert_eq!(rt.state.doc.board.page().marks, [resized]);
    rt.click("undo");
    assert_eq!(rt.state.doc.board.page().marks, both);
    rt.click("tool-C");
    drag_with(&mut rt, Mods::ALT, (x + 40., y - 60.), (x + 40., y + 60.));
    assert_eq!(rt.state.tool, Tool::Cloud);
    assert!(rt.state.doc.board.page().marks.is_empty());
    rt.click("undo");
    assert_eq!(rt.state.doc.board.page().marks, both);
    rt.click("redo");
    assert!(rt.state.doc.board.page().marks.is_empty());
    rt.click("undo");
    rt.click("marks-tab");
    rt.click("clear");
    rt.click("clear-confirm");
    assert!(rt.state.doc.board.page().marks.is_empty());
    rt.click("undo");
    assert_eq!(rt.state.doc.board.page().marks, both);
}

#[test]
fn tool_memory_holds_and_note_preview() {
    let (mut rt, _dir) = viewer();
    rt.click("color-4");
    rt.click("width-2");
    rt.click("tool-M");
    assert_eq!((rt.state.color, rt.state.width), (2, 1));
    rt.click("color-3");
    rt.click("tool-P");
    assert_eq!((rt.state.color, rt.state.width), (4, 2));
    rt.click("tool-M");
    assert_eq!((rt.state.color, rt.state.width), (3, 1));
    let (x, y) = rt.find("sheet").unwrap();
    key(&mut rt, Key::Text(" ".into()));
    assert!(rt.state.space_pan);
    drag_with(&mut rt, rune::Mods::NONE, (x, y), (x + 45., y + 25.));
    rt.key_up(KeyEvent {
        key: Key::Text(" ".into()),
        mods: Default::default(),
    });
    rt.frame(0.01);
    assert!(!rt.state.space_pan);
    assert_eq!(rt.state.doc.board.count(), 0);
    assert_eq!(rt.state.tool, Tool::Highlight);
    rt.click("tool-N");
    rt.click("sheet");
    rt.paste("Move the outlet");
    key(&mut rt, Key::Enter);
    rt.pointer_move(x + 1., y + 2.);
    rt.frame(0.016);
    assert!(rt.find("hover-note").is_some());
    key(&mut rt, Key::Text("i".into()));
    assert!(rt.state.doc.board.hidden);
    assert!(rt.find("hover-note").is_none());
    rt.key_up(KeyEvent {
        key: Key::Text("i".into()),
        mods: Default::default(),
    });
    rt.frame(0.01);
    assert!(!rt.state.doc.board.hidden);
    assert_eq!(rt.state.doc.board.count(), 1);
}

#[test]
fn constrained_shapes_resize_and_cancel_without_losing_the_note() {
    use rune::Mods;
    let (mut rt, _dir) = viewer();
    rt.click("tool-R");
    let (x, y) = rt.find("sheet").unwrap();
    drag_with(&mut rt, Mods::SHIFT, (x, y), (x + 95., y + 47.));
    let [a, b, c, d] = rt.state.doc.board.page().marks[0].bounds();
    assert!(((c - a) - (d - b)).abs() < 0.01);
    rt.click("tool-N");
    rt.click("sheet");
    rt.paste("Keep clearance");
    key(&mut rt, Key::Enter);
    let original = rt.state.doc.board.page().marks[0].clone();
    rt.click("tool-V");
    rt.click("sheet");
    drag_with(&mut rt, Mods::NONE, (x + 95., y + 95.), (x + 147., y + 68.));
    let resized = rt.state.doc.board.page().marks[0].clone();
    assert_eq!(resized.note, "Keep clearance");
    assert_eq!(resized.points[0], original.points[0]);
    assert!(resized.points[1][0] > original.points[1][0]);
    assert!(resized.points[1][1] < original.points[1][1]);
    rt.pointer_down(x, y);
    rt.pointer_move(x - 20., y - 50.);
    rt.frame(0.016);
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.doc.board.page().marks, [resized]);
    rt.click("undo");
    assert_eq!(rt.state.doc.board.page().marks, [original]);
}
