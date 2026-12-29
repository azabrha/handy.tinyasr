//! The dictation state machine: what to do on each key, button and engine event.

/// Recordings shorter than this (0.3 s at 16 kHz) are dropped.
pub const MIN_SAMPLES: usize = 4800;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The hotkey was pressed: start a recording, or stop the one that runs.
    /// `samples` is the recorded length at 16 kHz (0 when nothing records).
    Toggle { samples: usize },
    /// The Stop button: stop the recording that runs; it never starts one.
    Stop { samples: usize },
    /// The engine finished (with or without text).
    Done,
    /// Esc or the Cancel button: drop the recording or the text being made; nothing is pasted.
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    StartRecording,
    StopAndTranscribe,
    DropRecording,
    /// Stop the microphone and drop the audio (Cancel while recording).
    CancelRecording,
    /// Ignore the result of the job that runs (Cancel while transcribing).
    CancelTranscription,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Idle,
    Recording,
    Transcribing,
}

/// Idle -> Recording (toggle) -> Transcribing (toggle or stop) -> Idle (done).
/// Cancel goes back to Idle from Recording and from Transcribing.
#[derive(Default)]
pub struct Flow {
    state: State,
}

impl Flow {
    pub fn on(&mut self, e: Event) -> Action {
        let (state, action) = match (self.state, e) {
            (State::Idle, Event::Toggle { .. }) => (State::Recording, Action::StartRecording),
            (State::Recording, Event::Toggle { samples } | Event::Stop { samples })
                if samples < MIN_SAMPLES =>
            {
                (State::Idle, Action::DropRecording)
            }
            (State::Recording, Event::Toggle { .. } | Event::Stop { .. }) => {
                (State::Transcribing, Action::StopAndTranscribe)
            }
            (State::Transcribing, Event::Done) => (State::Idle, Action::None),
            (State::Recording, Event::Cancel) => (State::Idle, Action::CancelRecording),
            (State::Transcribing, Event::Cancel) => (State::Idle, Action::CancelTranscription),
            (s, _) => (s, Action::None),
        };
        self.state = state;
        action
    }

    /// True while the microphone records.
    pub fn recording(&self) -> bool {
        self.state == State::Recording
    }

    /// True while the engine works on the final text.
    pub fn busy(&self) -> bool {
        self.state == State::Transcribing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Event = Event::Toggle { samples: 0 };
    const LONG: Event = Event::Toggle { samples: 16_000 };
    const STOP_LONG: Event = Event::Stop { samples: 16_000 };

    #[test]
    fn flow_normal_cycle() {
        let mut f = Flow::default();
        // Once with the hotkey and once with the Stop button.
        for stop in [
            Event::Toggle {
                samples: MIN_SAMPLES,
            },
            Event::Stop {
                samples: MIN_SAMPLES,
            },
        ] {
            assert!(!f.recording() && !f.busy());
            assert_eq!(f.on(START), Action::StartRecording);
            assert!(f.recording() && !f.busy());
            assert_eq!(f.on(stop), Action::StopAndTranscribe);
            assert!(!f.recording() && f.busy());
            assert_eq!(f.on(Event::Done), Action::None);
            assert!(!f.busy());
        }
    }

    #[test]
    fn flow_short_recording_dropped() {
        let mut f = Flow::default();
        for stop in [
            Event::Toggle {
                samples: MIN_SAMPLES - 1,
            },
            Event::Stop { samples: 0 },
        ] {
            assert_eq!(f.on(START), Action::StartRecording);
            assert_eq!(f.on(stop), Action::DropRecording);
            assert!(!f.recording());
        }
        // Back to Idle: the next press starts a new recording.
        assert_eq!(f.on(START), Action::StartRecording);
    }

    #[test]
    fn flow_toggle_while_transcribing_ignored() {
        let mut f = Flow::default();
        f.on(START);
        f.on(LONG);
        assert_eq!(f.on(START), Action::None);
        assert_eq!(f.on(LONG), Action::None);
        assert_eq!(f.on(STOP_LONG), Action::None);
        assert_eq!(f.on(Event::Done), Action::None);
        assert_eq!(f.on(START), Action::StartRecording);
    }

    #[test]
    fn flow_cancel() {
        let mut f = Flow::default();
        // Nothing to cancel while idle.
        assert_eq!(f.on(Event::Cancel), Action::None);
        assert_eq!(f.on(START), Action::StartRecording);
        assert_eq!(f.on(Event::Cancel), Action::CancelRecording);
        assert!(!f.recording() && !f.busy());
        // A second Cancel does nothing; the next press starts a new recording.
        assert_eq!(f.on(Event::Cancel), Action::None);
        assert_eq!(f.on(START), Action::StartRecording);
        assert_eq!(f.on(STOP_LONG), Action::StopAndTranscribe);
        assert_eq!(f.on(Event::Cancel), Action::CancelTranscription);
        assert!(!f.recording() && !f.busy());
        // The late Done of the cancelled job changes nothing.
        assert_eq!(f.on(Event::Done), Action::None);
        assert_eq!(f.on(START), Action::StartRecording);
    }

    #[test]
    fn flow_stop_and_done_while_idle_ignored() {
        let mut f = Flow::default();
        // The Stop button never starts a recording.
        assert_eq!(f.on(STOP_LONG), Action::None);
        assert_eq!(f.on(Event::Done), Action::None);
        assert!(!f.recording());
        assert_eq!(f.on(START), Action::StartRecording);
        // A late Done while recording does not stop the recording.
        assert_eq!(f.on(Event::Done), Action::None);
        assert!(f.recording());
        assert_eq!(f.on(STOP_LONG), Action::StopAndTranscribe);
    }
}
