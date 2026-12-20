use crate::{
    Dialog, State, export,
    package::{Delivery, Job, Take},
    review::{Change, Timeline},
};
use rune_media::{Recorder, RecorderState};
use std::{
    fs,
    sync::{Arc, mpsc},
};
use tempfile::TempDir;

pub struct Session {
    pub mic: Recorder,
    pub timeline: Timeline,
    dir: TempDir,
    notified: bool,
    last_display: Option<(RecorderState, u64, u8)>,
}

impl Session {
    pub fn display(&self) -> (RecorderState, u64, u8) {
        let state = self.mic.state();
        let bars = if state == RecorderState::Recording {
            (self.mic.level().meter() * 12.).ceil() as u8
        } else {
            0
        };
        (state, self.mic.elapsed() as u64, bars)
    }
}

pub struct Export {
    pub updates: mpsc::Receiver<Update>,
    pub copy_prompt: bool,
}

pub enum Update {
    Encoding(u8),
    Done(Result<Delivery, String>),
}

impl State {
    pub fn apply(&mut self, page: usize, change: Change) {
        if matches!(
            change,
            Change::Put { .. }
                | Change::Replace(_)
                | Change::Draw { .. }
                | Change::Remove { .. }
                | Change::EditNote { .. }
        ) {
            self.doc.edited_since_export = true;
        }
        self.doc.board.apply(page, &change);
        if let Some(s) = &mut self.session {
            if s.mic.state() == RecorderState::Paused && matches!(change, Change::Pointer(_)) {
                return;
            }
            s.timeline
                .record((s.mic.elapsed() * 1000.) as u64, page, change);
        }
    }

    pub fn change(&mut self, c: Change) {
        self.apply(self.page(), c);
    }

    fn start(&mut self) -> Result<(), String> {
        fs::create_dir_all(&self.output)
            .and_then(|_| tempfile::NamedTempFile::new_in(&self.output))
            .map_err(|e| format!("Choose a writable review folder in Settings. {e}"))?;
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let dir = builder
            .prefix("redline-")
            .tempdir()
            .map_err(|e| format!("Cannot start this recording. {e}"))?;
        let mic = Recorder::to_file(dir.path().join("voice.wav"));
        // Even dimensions for 4:2:0. Lock this aspect ratio through resizes/sheet rail changes.
        let factor = (1920. / self.area[0]).min(1440. / self.area[1]);
        let viewport = self
            .area
            .map(|v| ((v * factor * 0.5).round() as u32).max(1) * 2);
        self.release_holds();
        let timeline = Timeline::new(viewport, self.doc.board.clone());
        mic.start();
        self.session = Some(Session {
            mic,
            timeline,
            dir,
            notified: false,
            last_display: None,
        });
        Ok(())
    }

    fn stop(&mut self, mut session: Session) -> Result<(), String> {
        let audio = session
            .mic
            .stop()
            .map_err(|e| format!("The recording could not be saved. {e}"))?;
        let ms = (audio.duration * 1000.).round() as u64;
        if ms == 0 {
            return Err("No audio was captured. Check the microphone and try again.".into());
        }
        session.timeline.finish(ms);
        session.dir.disable_cleanup(true);
        self.take = Some(Arc::new(Take {
            dir: session.dir.path().to_path_buf(),
            timeline: session.timeline,
        }));
        self.scratch = Some(session.dir);
        self.delivery = None;
        self.include_take = true;
        self.package(false);
        Ok(())
    }

    pub fn toggle(&mut self) {
        if self.busy() || self.gesture != crate::edit::Gesture::None {
            return;
        }
        self.dismiss();
        let Some(session) = self.session.take() else {
            self.encoder_check.request((), |()| export::check_encoder());
            return;
        };
        if let Err(e) = self.stop(session) {
            self.error(e);
        }
    }

    pub fn pause(&mut self) {
        if let Some(s) = &self.session {
            match s.mic.state() {
                RecorderState::Paused => s.mic.resume(),
                RecorderState::Recording => s.mic.pause(),
                _ => {}
            }
        }
    }

    pub fn package(&mut self, copy_prompt: bool) {
        if self.locked() {
            return;
        }
        self.save();
        let job = Job {
            plan: self.doc.plan.clone(),
            name: self.doc.name.clone(),
            board: self.doc.board.clone(),
            folder: self.output.clone(),
            take: if self.include_take {
                self.take.clone()
            } else {
                None
            },
        };
        let (send, recv) = mpsc::channel();
        self.export = Some(Export {
            updates: recv,
            copy_prompt,
        });
        self.copied = false;
        std::thread::spawn(move || {
            let result = job.run(|percent| {
                let _ = send.send(Update::Encoding(percent));
            });
            let _ = send.send(Update::Done(result));
        });
    }

    pub fn poll_recording(&mut self, tx: &mut rune::Tx) -> bool {
        if let Some(result) = self.encoder_check.take() {
            // A close prompt or another error during the check cancels recording.
            if self.dialog == Dialog::None
                && let Err(e) = result.and_then(|()| self.start())
            {
                self.error(e);
            }
            return true;
        }
        if let Some(session) = &mut self.session {
            let display = session.display();
            match &display.0 {
                RecorderState::Failed(e) => {
                    self.session = None;
                    self.error(format!("Microphone unavailable. {e} You can still export a review without narration."));
                }
                RecorderState::Interrupted(e)
                    if !session.notified
                        && self.dialog == Dialog::None
                        && self.gesture == crate::edit::Gesture::None =>
                {
                    session.notified = true;
                    self.error(format!("Recording stopped because {e}. Press Finish to save the audio captured so far."));
                }
                _ => {
                    // Idle and paused reviews only need a redraw for a visible
                    // change in the timer, meter or recorder status.
                    if session.last_display.as_ref() == Some(&display) {
                        return false;
                    }
                    session.last_display = Some(display);
                }
            }
            return true;
        }
        if let Some(job) = &self.export {
            let mut changed = false;
            let result = loop {
                match job.updates.try_recv() {
                    Err(mpsc::TryRecvError::Empty) => return changed,
                    Err(_) => break Err("The export worker stopped.".into()),
                    Ok(Update::Encoding(p)) => {
                        self.encoding = Some(p);
                        changed = true;
                    }
                    Ok(Update::Done(v)) => break v,
                }
            };
            let copy_prompt = job.copy_prompt;
            self.export = None;
            self.encoding = None;
            match result {
                Ok(delivery) => {
                    if delivery.video
                        && let Some(dir) = &mut self.scratch
                    {
                        dir.disable_cleanup(false);
                    }
                    eprintln!("Review saved to {}", delivery.path.display());
                    self.doc.edited_since_export = false;
                    if copy_prompt {
                        delivery.copy_prompt(tx);
                    }
                    self.delivery = Some(delivery);
                    self.dialog = Dialog::Delivery;
                }
                Err(e) => {
                    let info = self
                        .take
                        .as_ref()
                        .filter(|_| self.include_take)
                        .map(|t| format!(" Recording files are in {}.", t.dir.display()))
                        .unwrap_or_default();
                    self.error(format!(
                        "Could not export this review. {e}{info} Choose Export again to retry."
                    ));
                }
            }
            return true;
        }
        false
    }
}
