use super::Soft;
use super::stretch::Firm;

const BEARS: f32 = 0.2;
const HOLDS: f32 = 200.0;
const FIRST: f32 = 1.5;
const LEVELS: u8 = 24;

impl Soft {
    fn dense(&self) -> f32 {
        let full: f32 = self.cells.iter().map(|cell| cell.full).sum();
        self.whole / (full * self.grain * self.grain * self.grain)
    }

    fn over(&self, speed: f32) -> f32 {
        let bears = Firm::new(self.firmness, self.grain).bears(self.dense());
        (speed - bears * BEARS).max(0.0)
    }

    pub(crate) fn calms(&self, speed: f32) -> f32 {
        self.damping + HOLDS * self.over(speed) / self.wide
    }

    pub(crate) fn brace(&mut self, h: f32, speed: f32) -> f32 {
        let firm = Firm::new(self.firmness, self.grain);
        let heavy = self.dense() * self.grain;
        let more = HOLDS * heavy * self.wide * self.over(speed) / (h * firm.most());
        let before = self.brace;
        let needs = 1.0 + more;
        if needs > before || needs * 4.0 <= before {
            self.brace = 1.0;
            for _ in 0..LEVELS {
                if needs <= self.brace * FIRST {
                    break;
                }
                self.brace *= 2.0;
            }
        }
        (before / self.brace).min(1.0).sqrt()
    }
}
