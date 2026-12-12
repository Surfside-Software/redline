mod export;
mod plan;
mod review;
mod ui;
use plan::Plan;
use review::*;
use rune::{AppSpec, Pixels, Tx};
use rune_media::{Recorder, RecorderState};
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

struct Session {
    dir: PathBuf,
    mic: Recorder,
    review: Review,
}

struct State {
    name: String,
    plan: Arc<Plan>,
    pixels: Pixels,
    page: Page,
    pan_start: Point,
    session: Option<Session>,
    export: Option<mpsc::Receiver<String>>,
    status: String,
    output: PathBuf,
}

impl State {
    fn new(name: String, plan: Plan, output: PathBuf) -> Self {
        let image = &plan.image;
        Self {
            name,
            pixels: Pixels::from_rgba(image.width(), image.height(), image.data().to_vec()),
            page: Page::new(plan.size),
            plan: Arc::new(plan),
            pan_start: [0.; 2],
            session: None,
            export: None,
            status: "Ready".into(),
            output,
        }
    }

    fn change(&mut self, change: Change) {
        if let Some(s) = &mut self.session {
            s.review.record((s.mic.elapsed() * 1000.) as u64, change);
        }
        self.page.apply(change);
    }

    fn start(&mut self) -> std::io::Result<()> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        fs::create_dir_all(&self.output)?;
        let mut dir = self.output.join(format!("review-{stamp}"));
        let mut suffix = 0;
        while let Err(error) = fs::create_dir(&dir) {
            if error.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(error);
            }
            suffix += 1;
            dir = self.output.join(format!("review-{stamp}-{suffix}"));
        }
        fs::write(dir.join("sheet.svg"), &self.plan.source)?;
        let mic = Recorder::to_file(dir.join("voice.wav"));
        let review = Review::new(self.plan.size, self.page.clone());
        mic.start();
        self.session = Some(Session { mic, dir, review });
        Ok(())
    }

    fn stop(&mut self, mut s: Session) -> Result<(), String> {
        let elapsed = s.mic.elapsed();
        let audio = s.mic.stop();
        s.review.duration_ms =
            (1000. * audio.as_ref().map(|a| a.duration).unwrap_or(elapsed)) as u64;
        let json = serde_json::to_vec_pretty(&s.review).map_err(|e| e.to_string())?;
        fs::write(s.dir.join("review.json"), json).map_err(|e| e.to_string())?;
        audio?;
        let (send, recv) = mpsc::channel();
        self.export = Some(recv);
        let plan = self.plan.clone();
        self.status = "Rendering video…".into();
        std::thread::spawn(move || {
            let message = match export::video(&s.dir, &s.review, &plan) {
                Ok(()) => format!("Saved  {}", s.dir.display()),
                Err(e) => format!("{e} · Source saved in {}", s.dir.display()),
            };
            eprintln!("{message}");
            let _ = send.send(message);
        });
        Ok(())
    }

    fn toggle(&mut self) {
        if self.export.is_some() {
            return;
        }
        let result = if let Some(session) = self.session.take() {
            self.stop(session)
        } else {
            self.start().map_err(|e| e.to_string())
        };
        if let Err(e) = result {
            self.status = format!("Recording error · {e}");
            eprintln!("{}", self.status);
        }
    }
}

fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    let before = s.status.clone();
    if let Some(session) = &s.session {
        let mic = &session.mic;
        s.status = match mic.state() {
            RecorderState::Recording => {
                let t = mic.elapsed() as u64;
                format!(
                    "Recording  {:02}:{:02}  ·  Mic {:3.0}%",
                    t / 60,
                    t % 60,
                    mic.level().meter() * 100.
                )
            }
            RecorderState::Failed(e) | RecorderState::Interrupted(e) => {
                format!("Mic error · {e} · Press Stop")
            }
            _ => "Opening microphone…".into(),
        };
    }
    if let Some(job) = &s.export {
        match job.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {}
            result => {
                s.status = result.unwrap_or_else(|_| "Export worker stopped".into());
                s.export = None;
            }
        }
    }
    if s.session.is_some() || s.export.is_some() {
        tx.wake_after(Duration::from_millis(100));
    }
    s.status != before
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1).peekable();
    let (name, source) = if args.peek().is_some_and(|p| !p.starts_with('-')) {
        let path = PathBuf::from(args.next().unwrap());
        (
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?,
        )
    } else {
        (
            "E-101   /   Studio renovation".to_owned(),
            include_bytes!("../assets/studio.svg").to_vec(),
        )
    };
    let state = State::new(name, Plan::load(source)?, "reviews".into());
    let spec = AppSpec {
        min_size: Some((760., 480.)),
        poll: Some(poll),
        ..AppSpec::without_init("Redline", (1152., 756.), ui::view)
    };
    spec.with_state(state)
        .args(args)
        .on_close_request(|s, _| {
            if s.session.is_some() || s.export.is_some() {
                rune::CloseResponse::Defer
            } else {
                rune::CloseResponse::Close
            }
        })
        .run();
    Ok(())
}

#[cfg(test)]
mod tests;
