use loom_core::{HashReport, StateHash, Tick};
use loom_play::{Failed, Game};
use loom_render::{Gpu, Scene};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::BTreeMap;

thread_local! {
    /// How many toys this thread has started.
    pub static STARTS: Cell<u32> = const { Cell::new(0) };
}

/// Where the toy panics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum In {
    Start,
    Take,
    Tick,
    Offer,
    Tell,
    Judge,
    State,
    Show,
}

/// What is wrong with the toy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Wrong {
    #[default]
    Nothing,
    Sum(f64),
    Every,
    Long(f64),
    Panics(In),
    Stands,
    Once,
    Two,
    Twice,
    Ten,
}

/// A sum of the numbers it is given.
#[derive(Debug)]
pub struct Toy {
    wrong: Wrong,
    nth: u32,
    tick: u64,
    pub sum: f64,
    pub seen: Vec<(u64, f64)>,
}

impl Toy {
    fn panics(&self, place: In) {
        let now = (self.sum - 3.0).abs() < 0.1 || place == In::Start;
        assert!(
            !(now && self.wrong == Wrong::Panics(place)),
            "{place:?} at three"
        );
    }
}

impl Game for Toy {
    const SIM: u32 = 7;
    type Setup = Wrong;
    type Command = f64;
    type Props = ();

    fn start(setup: &Wrong, save: Option<&[u8]>) -> Result<Self, Failed> {
        let (tick, sum) = save.map_or(Ok((0, 0.0)), serde_json::from_slice)?;
        let toy = Self {
            wrong: *setup,
            nth: STARTS.replace(STARTS.get() + 1),
            tick,
            sum,
            seen: Vec::new(),
        };
        toy.panics(In::Start);
        Ok(toy)
    }

    fn take(&mut self, command: &f64) {
        self.sum += command;
        self.seen.push((self.tick, *command));
        self.panics(In::Take);
    }

    fn tick(&mut self) {
        self.panics(In::Tick);
        self.tick += u64::from(self.wrong != Wrong::Stands);
    }

    fn offer(&self) -> Vec<f64> {
        self.panics(In::Offer);
        vec![0.0, 1.0]
    }

    fn tell(&self) -> Vec<String> {
        self.panics(In::Tell);
        vec![format!("The sum is {}.", self.sum)]
    }

    fn judge(&self) -> Vec<String> {
        self.panics(In::Judge);
        let high = || vec!["The sum is too high.".to_owned()];
        match self.wrong {
            Wrong::Sum(most) if self.sum >= most => high(),
            Wrong::Once if self.nth == 0 && self.tick >= 300 => high(),
            Wrong::Long(most)
                if f64::from(u32::try_from(self.tick).unwrap()) + self.sum >= most =>
            {
                high()
            }
            Wrong::Every => vec![format!("Start {} is wrong.", self.nth)],
            Wrong::Two if self.sum > 1.0 => vec!["One.".into(), "Two.".into()],
            Wrong::Twice if self.sum > 1.0 => {
                ["Stuck.", "Lost.", "Stuck."].map(str::to_owned).into()
            }
            Wrong::Ten if self.sum > 1.0 => {
                (0..10).map(|it| format!("Ant {it} is stuck.")).collect()
            }
            _ => Vec::new(),
        }
    }

    fn state(&self) -> Result<HashReport, Failed> {
        self.panics(In::State);
        Ok(HashReport {
            tick: Tick(self.tick),
            total: StateHash::of(&[self.tick.to_le_bytes(), self.sum.to_le_bytes()].concat()),
            sections: BTreeMap::new(),
        })
    }

    fn show(&self, _: &mut Gpu, (): &mut ()) -> Option<Scene> {
        self.panics(In::Show);
        None
    }
}
