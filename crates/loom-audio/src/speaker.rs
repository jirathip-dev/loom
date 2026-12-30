#[cfg(kani)]
mod proofs;

use std::io;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use crate::level::clean;
use crate::{Mixer, Output, Status};

const AGAIN: f32 = 3.0;

/// The default output device, opened on a thread of its own and looked for again whenever there is none.
pub struct Speaker {
    output: Output,
    cushion: f32,
    search: Search,
}

impl Speaker {
    /// Starts to open the default device with an [`Output::open`] cushion. Until it is open, nothing is heard and nobody waits.
    #[must_use]
    pub fn open(cushion: f32) -> Self {
        Self::starting(cushion, spawn(move || Output::open(cushion)))
    }

    fn starting(cushion: f32, opening: io::Result<Receiver<Output>>) -> Self {
        let mut speaker = Self::unheard(cushion);
        let failed = speaker.search.begin(opening);
        speaker.take_up(failed);
        speaker
    }

    fn take_up(&mut self, found: Option<Output>) {
        if let Some(found) = found {
            self.output = found;
        }
    }

    /// A speaker that never looks for a device, for a muted game or a test.
    #[must_use]
    pub fn silent() -> Self {
        Self::unheard(0.0)
    }

    fn unheard(cushion: f32) -> Self {
        Self {
            output: Output::silent(),
            cushion,
            search: Search::default(),
        }
    }

    /// Plays what `dt` more seconds need, once a frame, through a device that has opened since the last one too.
    pub fn play(&mut self, mixer: &mut Mixer, dt: f32) {
        let opened = self.search.opened();
        self.take_up(opened);
        self.output.pump(mixer, dt);
        let cushion = self.cushion;
        let open = move || Output::open(cushion);
        let failed = self.search.look(self.output.status(), dt, || spawn(open));
        self.take_up(failed);
    }
}

fn spawn(open: impl FnOnce() -> Output + Send + 'static) -> io::Result<Receiver<Output>> {
    let (answer, opening) = channel();
    thread::Builder::new().spawn(move || drop(answer.send(open())))?;
    Ok(opening)
}

const fn sought(status: &Status) -> bool {
    !matches!(status, Status::Playing | Status::Silent)
}

#[derive(Default)]
struct Search {
    opening: Option<Receiver<Output>>,
    waited: f32,
}

impl Search {
    fn begin(&mut self, opening: io::Result<Receiver<Output>>) -> Option<Output> {
        self.waited = 0.0;
        match opening {
            Ok(opening) => {
                self.opening = Some(opening);
                None
            }
            Err(error) => Some(Output::refused(error.to_string())),
        }
    }

    fn opened(&mut self) -> Option<Output> {
        let found = match self.opening.as_ref()?.try_recv() {
            Ok(found) => found,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                Output::refused("the thread that opens it panicked".into())
            }
        };
        self.opening = None;
        Some(found)
    }

    fn look(
        &mut self,
        status: &Status,
        dt: f32,
        open: impl FnOnce() -> io::Result<Receiver<Output>>,
    ) -> Option<Output> {
        if self.opening.is_some() || !sought(status) {
            return None;
        }
        self.waited += clean(dt, 0.0, AGAIN);
        if self.waited < AGAIN {
            return None;
        }
        self.begin(open())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Play, VoiceId};
    use loom_streams::{Seed, StreamName, Streams};
    use std::cell::Cell;
    use std::sync::mpsc::Sender;

    const FRAME: f32 = 1.0 / 60.0;

    fn tries(status: &Status, seconds: u16) -> usize {
        let mut search = Search::default();
        let mut tried = 0;
        for _ in 0..seconds * 60 {
            let failed = search.look(status, FRAME, || {
                tried += 1;
                spawn(Output::silent)
            });
            assert!(failed.is_none(), "it is taken up below");
            if let Some(opening) = search.opening.take() {
                assert!(opening.recv().is_ok());
            }
        }
        tried
    }

    #[test]
    fn a_device_that_is_missing_unsupported_refused_or_lost_is_tried_every_few_seconds() {
        for status in [
            Status::NoDevice,
            Status::Unsupported("0 channels".into()),
            Status::Refused("busy".into()),
            Status::Lost,
        ] {
            assert_eq!(tries(&status, 2), 0, "{status:?} is not tried at once");
            assert_eq!(tries(&status, 4), 1, "{status:?}");
            assert_eq!(tries(&status, 31), 10, "{status:?}");
        }
    }

    #[test]
    fn a_silent_or_a_playing_output_is_left_alone() {
        for status in [Status::Silent, Status::Playing] {
            assert_eq!(tries(&status, 60), 0, "{status:?}");
        }
    }

    #[test]
    fn frames_go_on_while_a_device_is_slow_to_open_and_it_is_tried_once() {
        let (answer, opening) = channel();
        let mut search = Search::default();
        assert!(search.begin(Ok(opening)).is_none());
        for _ in 0..600 {
            assert!(search.opened().is_none());
            let failed = search.look(&Status::NoDevice, FRAME, || {
                unreachable!("one is still opening")
            });
            assert!(failed.is_none());
        }
        assert!(search.opening.is_some());
        assert!(answer.send(Output::silent()).is_ok());
        assert!(search.opened().is_some(), "the opened one is taken up");
        assert!(search.opening.is_none());
    }

    #[test]
    fn a_device_is_found_again_through_any_run_of_losses() {
        for seed in 0..40 {
            let mut dice = Streams::new(Seed(seed));
            let dice = dice.of(StreamName("device"));
            let mut search = Search::default();
            let (mut tries, mut waited, mut answer) = (0, 0.0, None::<Sender<Output>>);
            for _ in 0..4000 {
                let status = match dice.below(8) {
                    0 => Status::Silent,
                    1 => Status::Playing,
                    2 => Status::Unsupported("0 channels".into()),
                    3 => Status::Refused("busy".into()),
                    4 | 5 => Status::Lost,
                    _ => Status::NoDevice,
                };
                let dt = dice.unit() * 0.1;
                let ready = answer.take_if(|_| dice.chance(0.05));
                if let Some(answer) = &ready {
                    assert!(answer.send(Output::silent()).is_ok());
                }
                assert_eq!(
                    search.opened().is_some(),
                    ready.is_some(),
                    "seed {seed}: it is taken up at once"
                );
                let (next, opening) = channel();
                assert!(search.look(&status, dt, || Ok(opening)).is_none());
                if answer.is_some() {
                    continue;
                }
                let gone = !matches!(status, Status::Silent | Status::Playing);
                waited += if gone { dt } else { 0.0 };
                let due = gone && waited >= 3.0;
                assert_eq!(search.opening.is_some(), due, "seed {seed}: after {waited}");
                if due {
                    answer = Some(next);
                    waited = 0.0;
                    tries += 1;
                }
            }
            assert!(tries > 10, "seed {seed}: only {tries} tries");
        }
    }

    #[test]
    fn a_thread_that_does_not_start_or_panics_is_tried_again() {
        let mut mixer = Mixer::new(48_000, 8, Seed(7));
        let mut unstarted = Speaker::starting(0.04, Err(io::Error::other("no threads")));
        let gone = spawn(|| unreachable!("the driver gave way"));
        assert!(gone.as_ref().is_ok_and(|gone| gone.recv().is_err()));
        let mut panicked = Speaker::starting(0.04, gone);
        panicked.play(&mut mixer, 0.0);
        for speaker in [&mut unstarted, &mut panicked] {
            let status = speaker.output.status().clone();
            assert!(matches!(status, Status::Refused(_)), "{status:?}");
            let early = || unreachable!("it is not tried at once");
            assert!(speaker.search.look(&status, 2.9, early).is_none());
            let (answer, opening) = channel();
            assert!(answer.send(Output::silent()).is_ok());
            let failed = speaker.search.look(&status, 0.2, || Ok(opening));
            assert!(failed.is_none());
            let found = speaker.search.opened();
            assert!(found.is_some_and(|found| *found.status() == Status::Silent));
        }
    }

    #[test]
    fn a_device_that_can_be_played_is_taken_up_after_one_that_could_not() {
        let mut mixer = Mixer::new(48_000, 8, Seed(7));
        let (answer, opening) = channel();
        let mut speaker = Speaker::starting(0.04, Ok(opening));
        assert!(answer.send(Output::unsupported()).is_ok());
        speaker.play(&mut mixer, 0.0);
        let status = speaker.output.status().clone();
        assert!(matches!(status, Status::Unsupported(_)), "{status:?}");
        let (answer, opening) = channel();
        assert!(speaker.search.look(&status, 3.0, || Ok(opening)).is_none());
        let (device, _heard) = Output::simulated();
        assert!(answer.send(device).is_ok(), "it is looked for again");
        speaker.play(&mut mixer, FRAME);
        assert_eq!(speaker.output.status(), &Status::Playing);
    }

    #[test]
    fn a_broken_time_neither_brings_the_next_try_nearer_nor_puts_it_off() {
        let mut search = Search::default();
        let early = || unreachable!("it is not three seconds yet");
        for dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1e9, 2.9] {
            assert!(search.look(&Status::Lost, dt, early).is_none());
        }
        let (_answer, opening) = channel();
        assert!(search.look(&Status::Lost, 0.2, || Ok(opening)).is_none());
        assert!(search.opening.is_some(), "it is looked for again");
        let (_answer, opening) = channel();
        let mut search = Search::default();
        assert!(search.look(&Status::Lost, 3.0, || Ok(opening)).is_none());
        assert!(search.opening.is_some(), "three seconds are enough");
    }

    struct Held {
        until: Receiver<()>,
        ended: Sender<()>,
    }

    impl Drop for Held {
        fn drop(&mut self) {
            assert!(self.until.recv().is_err(), "it is let go");
            assert!(self.ended.send(()).is_ok());
        }
    }

    thread_local! {
        static HELD: Cell<Option<Held>> = const { Cell::new(None) };
    }

    #[test]
    fn a_device_is_taken_up_before_the_thread_that_opened_it_has_ended() {
        let (hold, until) = channel();
        let (ended, end) = channel();
        let opening = spawn(move || {
            HELD.set(Some(Held { until, ended }));
            Output::silent()
        });
        let mut speaker = Speaker::starting(0.04, opening);
        let mut mixer = Mixer::new(48_000, 8, Seed(7));
        while speaker.search.opening.is_some() {
            speaker.play(&mut mixer, FRAME);
            thread::yield_now();
        }
        assert_eq!(end.try_recv(), Err(TryRecvError::Empty));
        drop(hold);
        assert!(end.recv().is_ok(), "the thread was still there");
    }

    #[test]
    fn a_sound_started_as_the_device_opens_is_heard_from_its_first_sample() {
        let cue = |mixer: &mut Mixer| -> Option<VoiceId> {
            let cue = mixer.add_clip(&[0.5; 480], 48_000)?;
            mixer.play(Play::new(cue))
        };
        let [mut late, mut early] = [(); 2].map(|()| Mixer::new(48_000, 8, Seed(7)));
        let (device, mut heard) = Output::simulated();
        let (answer, opening) = channel();
        let mut speaker = Speaker::starting(0.04, Ok(opening));
        speaker.play(&mut late, FRAME);
        assert!(answer.send(device).is_ok());
        assert!(cue(&mut late).is_some());
        speaker.play(&mut late, FRAME);
        assert_eq!(speaker.output.status(), &Status::Playing);

        let (mut open, mut wanted) = Output::simulated();
        assert!(cue(&mut early).is_some());
        open.pump(&mut early, FRAME);
        let (heard, wanted) = (heard(480), wanted(480));
        assert!(wanted.iter().any(|sample| *sample > 0.2));
        assert_eq!(heard, wanted);
    }
}
