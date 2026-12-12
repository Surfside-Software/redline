use super::*;
use rune::{Env, Runtime};

fn viewer() -> Runtime<State> {
    let plan = Plan::load(include_bytes!("../assets/studio.svg").to_vec()).unwrap();
    let state = State::new("Test sheet".into(), plan, "target/test-reviews".into());
    let mut rt = Runtime::new(
        state,
        ui::view,
        (1152., 756.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    rt
}

#[test]
fn drawing_and_navigation_preserve_sheet_coordinates() {
    let mut rt = viewer();
    let (x, y) = rt.find("sheet").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 52., y + 23.);
    rt.pointer_up(x + 52., y + 23.);
    rt.frame(0.1);
    let p = rt.state.page.strokes[0][0];
    assert!(
        (p[0] - 640.).abs() < 1. && (p[1] - 360.).abs() < 1.,
        "{p:?}"
    );
    rt.secondary_down(x, y);
    rt.pointer_move(x + 90., y - 40.);
    rt.secondary_up(x + 90., y - 40.);
    rt.frame(0.1);
    assert!(rt.state.page.view.offset[0] > 80.);
    rt.wheel_event(rune::WheelEvent::new(0., 60.).at(x, y));
    rt.frame(0.1);
    assert_ne!(rt.state.page.view.scale, 1.);
    assert_eq!(rt.state.page.strokes[0][0], p);
    rt.click("fit");
    assert_eq!(rt.state.page.view, View::fit(rt.state.plan.size));
    rt.click("undo");
    assert!(rt.state.page.strokes.is_empty());
}

#[test]
fn denied_mic_does_not_discard_marks_or_claim_success() {
    let mut rt = viewer();
    rune_media::FakeMicrophone::silence()
        .permission(rune_media::MicPermission::Denied)
        .install();
    rt.click("record");
    rt.frame(0.1);
    let dir = rt.state.session.as_ref().unwrap().dir.clone();
    rt.click("record");
    assert!(
        rt.state.status.starts_with("Recording error"),
        "{}",
        rt.state.status
    );
    assert!(dir.join("review.json").exists());
    assert!(!dir.join("review.mp4").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires ffmpeg with libx264 and ffprobe on PATH"]
fn narrated_review() {
    let mut rt = viewer();
    use rune_media::FakeMicrophone;
    match std::env::var_os("REDLINE_TEST_WAV") {
        Some(path) => FakeMicrophone::wav(path),
        None => FakeMicrophone::sine(440., 0.25),
    }
    .install();
    rt.click("record");
    rt.frame(0.25);
    let dir = rt.state.session.as_ref().unwrap().dir.clone();
    let (x, y) = rt.find("sheet").unwrap();
    let (x, y) = (x + 96., y - 189.);
    for i in 0..=40 {
        let angle = i as f32 * std::f32::consts::TAU / 40.;
        let p = (x + 39. * angle.cos(), y + 27. * angle.sin());
        match i {
            0 => rt.pointer_down(p.0, p.1),
            40 => rt.pointer_up(p.0, p.1),
            _ => rt.pointer_move(p.0, p.1),
        };
        rt.frame(0.025);
    }
    rt.frame(0.25);
    rt.wheel_event(rune::WheelEvent::new(0., 100.).at(x, y));
    rt.frame(0.);
    rt.frame(2.);
    rt.click("record");
    let result = rt
        .state
        .export
        .take()
        .expect("export started")
        .recv_timeout(Duration::from_secs(60))
        .unwrap();
    assert!(result.starts_with("Saved"), "{result}");
    let review: Review =
        serde_json::from_slice(&fs::read(dir.join("review.json")).unwrap()).unwrap();
    assert!(review.events.len() >= 41);
    assert!(
        review
            .events
            .iter()
            .any(|e| matches!(e.change, Change::View(_)))
    );
    assert!(review.events.windows(2).all(|p| p[0].ms <= p[1].ms));
    assert!(review.duration_ms >= 3450);
    let probe = std::process::Command::new("ffprobe")
        .current_dir(&dir)
        .args(["-v", "error", "-of", "json", "-show_streams", "review.mp4"])
        .output()
        .unwrap();
    assert!(probe.status.success());
    let json: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
    let streams = json["streams"].as_array().unwrap();
    assert_eq!(streams.len(), 2);
    assert_eq!(streams[0]["codec_name"], "h264");
    assert_eq!(streams[1]["codec_name"], "aac");
    for stream in streams {
        let seconds = stream["duration"].as_str().unwrap().parse::<f64>().unwrap();
        assert!((seconds - review.duration_ms as f64 / 1000.).abs() < 0.05);
    }
    println!("Review saved to {}", dir.display());
}

#[test]
fn studio_sheet_has_visible_text_in_the_title_block() {
    let plan = Plan::load(include_bytes!("../assets/studio.svg").to_vec()).unwrap();
    let ink =
        (1240..1320).any(|y| (2220..2450).any(|x| plan.image.pixel(x, y).unwrap().red() < 150));
    assert!(
        ink,
        "E-101 missing from the title block. Check the installed fonts."
    );
}
