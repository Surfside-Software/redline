use crate::{
    Dialog, State, export,
    package::{Job, Take},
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
}

impl State {
    pub fn apply(&mut self, page: usize, change: Change) {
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
        if !self.encoder_checked {
            export::check_encoder()?;
            self.encoder_checked = true;
        }
        fs::create_dir_all(&self.output)
            .map_err(|e| format!("Choose a writable review folder in Settings. {e}"))?;
        let dir = tempfile::Builder::new()
            .prefix(".redline-")
            .tempdir_in(&self.output)
            .map_err(|e| format!("Cannot start this recording. {e}"))?;
        let mic = Recorder::to_file(dir.path().join("voice.wav"));
        // Even dimensions for 4:2:0. Lock this aspect ratio through resizes/sheet rail changes.
        let factor = (1920. / self.area[0]).min(1440. / self.area[1]);
        let viewport = self
            .area
            .map(|v| ((v * factor * 0.5).round() as u32).max(1) * 2);
        let timeline = Timeline::new(viewport, self.doc.board.clone());
        mic.start();
        self.session = Some(Session { mic, timeline, dir });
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
        self.include_take = true;
        self.package();
        Ok(())
    }

    pub fn toggle(&mut self) {
        if self.busy() || self.gesture != crate::edit::Gesture::None {
            return;
        }
        self.dismiss();
        let result = if let Some(session) = self.session.take() {
            self.stop(session)
        } else {
            self.start()
        };
        if let Err(e) = result {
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

    pub fn package(&mut self) {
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
        self.export = Some(recv);
        self.copied = false;
        std::thread::spawn(move || {
            let _ = send.send(job.run());
        });
    }

    pub fn poll_recording(&mut self) -> bool {
        if let Some(session) = &self.session {
            match session.mic.state() {
                RecorderState::Failed(e) => {
                    self.session = None;
                    self.error(format!("Microphone unavailable. {e} You can still export a review without narration."));
                }
                RecorderState::Interrupted(e) if self.dialog == Dialog::None => {
                    self.error(format!("The microphone disconnected. {e} Press Finish to keep the audio captured so far."));
                }
                _ => {}
            }
            return true;
        }
        if let Some(job) = &self.export {
            let result = match job.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(_) => Err("The export worker stopped.".into()),
                Ok(v) => v,
            };
            self.export = None;
            match result {
                Ok(delivery) => {
                    if delivery.video
                        && let Some(dir) = &mut self.scratch
                    {
                        dir.disable_cleanup(false);
                    }
                    eprintln!("Review saved to {}", delivery.path.display());
                    self.delivery = Some(delivery);
                    self.dialog = Dialog::Delivery;
                }
                Err(e) => {
                    let info = self
                        .take
                        .as_ref()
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
