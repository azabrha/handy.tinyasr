//! The push-to-talk state machine: what to do on each key and engine event.

/// Recordings shorter than this (0.3 s at 16 kHz) are dropped.
pub const MIN_SAMPLES: usize = 4800;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    KeyDown,
    /// The key was released; `samples` is the recorded length at 16 kHz.
    KeyUp {
        samples: usize,
    },
    /// The engine finished (with or without text).
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    StartRecording,
    StopAndTranscribe,
    DropRecording,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Idle,
    Recording,
    Transcribing,
}

/// Idle -> Recording (key down) -> Transcribing (key up) -> Idle (done).
#[derive(Default)]
pub struct Flow {
    state: State,
}

impl Flow {
    pub fn on(&mut self, e: Event) -> Action {
        let (state, action) = match (self.state, e) {
            (State::Idle, Event::KeyDown) => (State::Recording, Action::StartRecording),
            (State::Recording, Event::KeyUp { samples }) if samples < MIN_SAMPLES => {
                (State::Idle, Action::DropRecording)
            }
            (State::Recording, Event::KeyUp { .. }) => {
                (State::Transcribing, Action::StopAndTranscribe)
            }
            (State::Transcribing, Event::Done) => (State::Idle, Action::None),
            (s, _) => (s, Action::None),
        };
        self.state = state;
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Event = Event::KeyUp { samples: 16_000 };

    #[test]
    fn flow_normal_cycle() {
        let mut f = Flow::default();
        for _ in 0..2 {
            assert_eq!(f.on(Event::KeyDown), Action::StartRecording);
            let up = Event::KeyUp {
                samples: MIN_SAMPLES,
            };
            assert_eq!(f.on(up), Action::StopAndTranscribe);
            assert_eq!(f.on(Event::Done), Action::None);
        }
    }

    #[test]
    fn flow_short_press_dropped() {
        let mut f = Flow::default();
        assert_eq!(f.on(Event::KeyDown), Action::StartRecording);
        let up = Event::KeyUp {
            samples: MIN_SAMPLES - 1,
        };
        assert_eq!(f.on(up), Action::DropRecording);
        // Back to Idle: the next press starts a new recording.
        assert_eq!(f.on(Event::KeyDown), Action::StartRecording);
    }

    #[test]
    fn flow_keydown_while_transcribing_ignored() {
        let mut f = Flow::default();
        f.on(Event::KeyDown);
        f.on(LONG);
        assert_eq!(f.on(Event::KeyDown), Action::None);
        assert_eq!(f.on(LONG), Action::None);
        assert_eq!(f.on(Event::Done), Action::None);
        assert_eq!(f.on(Event::KeyDown), Action::StartRecording);
    }

    #[test]
    fn flow_keyup_while_idle_ignored() {
        let mut f = Flow::default();
        assert_eq!(f.on(LONG), Action::None);
        assert_eq!(f.on(Event::Done), Action::None);
        assert_eq!(f.on(Event::KeyDown), Action::StartRecording);
        // A repeated key down while recording does not start a second recording.
        assert_eq!(f.on(Event::KeyDown), Action::None);
        assert_eq!(f.on(Event::Done), Action::None);
        assert_eq!(f.on(LONG), Action::StopAndTranscribe);
    }
}
