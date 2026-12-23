//! Recording a voice while the video plays. The recorder itself comes from Rune and works the same
//! on macOS and Windows.

use rune::{Recorder, RecorderState, RecordFormat};
use std::path::Path;

/// Seconds counted down before it starts.
pub const COUNT: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Waiting for the microphone, which may ask for permission first.
    Opening,
    /// Already listening, and counting down until this time on the app's clock.
    Ready { until: f64 },
    Talking,
}

pub struct Take {
    pub mic: Recorder,
    pub step: Step,
    /// Where in the video it starts.
    pub start: f64,
    /// How much had been recorded when the video began to move.
    pub lead: f64,
}

impl Take {
    pub fn new(folder: &Path, start: f64) -> std::io::Result<Take> {
        std::fs::create_dir_all(folder)?;
        let n = (1..).find(|n| !folder.join(format!("Voice {n}.wav")).exists()).unwrap_or(1);
        let mic = Recorder::to_file(folder.join(format!("Voice {n}.wav"))).format(RecordFormat::Wav).sample_rate(48_000);
        Ok(Take { mic, step: Step::Opening, start, lead: 0.0 })
    }
    /// 3, 2, 1.
    pub fn count(&self, now: f64) -> Option<u32> {
        match self.step { Step::Ready { until } => Some((until - now).ceil().clamp(1.0, COUNT) as u32), _ => None }
    }
    /// Why it can't go on, as a sentence.
    pub fn trouble(&self) -> Option<String> {
        match self.mic.state() {
            RecorderState::Failed(_) if Recorder::permission() != rune::MicPermission::Granted => Some(DENIED.into()),
            RecorderState::Failed(_) => Some("The microphone couldn't start. Check that one is plugged in, then try again.".into()),
            _ => None,
        }
    }
}

const DENIED: &str = if cfg!(windows) {
    "The microphone is switched off for apps. Open Settings, then Privacy & security, then Microphone, and turn it on."
} else {
    "Edithelp isn't allowed to use the microphone. Open System Settings, then Privacy & Security, then Microphone, and turn on Edithelp."
};
