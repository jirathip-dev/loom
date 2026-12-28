mod letters;
mod props;
mod shots;

pub use props::Props;

use loom_audio::{Mixer, Part, Song, Wave, rows};
use loom_film::{Cue, Film, FilmError, Title};
use loom_streams::Seed;

const TICKS: u16 = 60;
const TICKS_A_STEP: u16 = 15;

pub const SEED: u64 = 266;

pub fn mixer() -> Mixer {
    Mixer::new(48_000, 64, Seed(SEED))
}

fn tune(mixer: &mut Mixer) -> Song {
    let bell = rows::layers(&[
        rows::ring(440.0, 0.5, [0.0, 0.9]),
        rows::ring(880.0, 0.12, [0.0, 0.4]),
    ]);
    let low = rows::layers(&[rows::slide(
        Wave::Triangle,
        [440.0, 440.0],
        0.6,
        [0.0, 0.02, 0.5, 0.6],
    )]);
    let parts = [
        Part {
            layers: bell,
            volume: 0.35,
            notes: "C5 . E5 . G5 . E5 . A4 . C5 . E5 . C5 . F4 . A4 . C5 . A4 . G4 . B4 . D5 . B4 . C5+E5",
        },
        Part {
            layers: low,
            volume: 0.3,
            notes: "C3 . . . . . . . A2 . . . . . . . F2 . . . . . . . G2 . . . . . . . C3",
        },
    ];
    Song::new(mixer, TICKS_A_STEP, parts)
}

/// The shots of plain shapes in `shots/`, with a tune under them and a title over the first.
pub fn film(size: (u32, u32), rate: u32, mixer: &mut Mixer) -> Result<Film<Props>, FilmError> {
    let mut film = Film::new(size, rate, shots::all(mixer))?;
    let tune = tune(mixer);
    film.cues.push(Cue::song(0.0, tune, TICKS));
    let (size, pixels) = letters::picture();
    if let Some(mut title) = Title::new(size, pixels) {
        (title.at, title.width) = ([0.5, 0.2], 0.7);
        (title.from, title.until) = (0.4, 2.8);
        film.titles.push(title);
    }
    film.ending = 0.6;
    Ok(film)
}
