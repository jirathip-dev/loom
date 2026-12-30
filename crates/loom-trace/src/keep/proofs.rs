use super::walk::{Done, Reader, Walk, Writer};
use super::{Kept, Kind, Laid, PaintError, read};

const MARK: u32 = 7;

fn no_words(_why: &str) -> PaintError {
    PaintError::Broken(String::new())
}

struct Tape {
    words: [u32; 10],
    at: usize,
    reads: bool,
}

impl Walk for Tape {
    fn word(&mut self, word: &mut u32) -> Done {
        if self.reads {
            *word = self.words[self.at];
        } else {
            self.words[self.at] = *word;
        }
        self.at += 1;
        Ok(())
    }

    fn many(&mut self, many: usize, _: usize) -> Result<usize, PaintError> {
        Ok(many)
    }
}

fn again<T: Kept + Default>(mut own: T) -> Option<T> {
    let mut tape = Tape {
        words: [0; 10],
        at: 0,
        reads: false,
    };
    own.walk(&mut tape).ok()?;
    let long = tape.at;
    (tape.at, tape.reads) = (0, true);
    let mut back = T::default();
    back.walk(&mut tape).ok()?;
    (tape.at == long).then_some(back)
}

fn same<const N: usize>(one: [f32; N], other: [f32; N]) -> bool {
    one.map(f32::to_bits) == other.map(f32::to_bits)
}

fn alike(one: Kind, other: Kind) -> bool {
    match (one, other) {
        (Kind::Solid, Kind::Solid) => true,
        (
            Kind::Sheer { opacity, edge },
            Kind::Sheer {
                opacity: a,
                edge: b,
            },
        ) => same([opacity, edge], [a, b]),
        (
            Kind::Puff { adds, lit, soft },
            Kind::Puff {
                adds: a,
                lit: b,
                soft: c,
            },
        ) => same([adds, lit, soft], [a, b, c]),
        (
            Kind::Water {
                deep,
                foam,
                waves,
                speed,
                clarity,
            },
            Kind::Water {
                deep: a,
                foam: b,
                waves: c,
                speed: d,
                clarity: e,
            },
        ) => same(deep, a) && same(foam, b) && same([waves, speed, clarity], [c, d, e]),
        (Kind::Falling { flake }, Kind::Falling { flake: a }) => flake == a,
        _ => false,
    }
}

fn comes_back(own: Kind) {
    assert!(again(own).is_some_and(|back| alike(own, back)));
}

#[kani::proof]
#[kani::unwind(13)]
#[kani::stub(super::walk::broken, no_words)]
fn a_saved_solid_surface_comes_back_bit_for_bit() {
    comes_back(Kind::Solid);
}

#[kani::proof]
#[kani::unwind(13)]
#[kani::stub(super::walk::broken, no_words)]
fn a_saved_sheer_surface_comes_back_bit_for_bit() {
    comes_back(Kind::Sheer {
        opacity: kani::any(),
        edge: kani::any(),
    });
}

#[kani::proof]
#[kani::unwind(13)]
#[kani::stub(super::walk::broken, no_words)]
fn a_saved_puff_surface_comes_back_bit_for_bit() {
    comes_back(Kind::Puff {
        adds: kani::any(),
        lit: kani::any(),
        soft: kani::any(),
    });
}

#[kani::proof]
#[kani::unwind(13)]
#[kani::stub(super::walk::broken, no_words)]
fn a_saved_water_surface_comes_back_bit_for_bit() {
    comes_back(Kind::Water {
        deep: kani::any(),
        foam: kani::any(),
        waves: kani::any(),
        speed: kani::any(),
        clarity: kani::any(),
    });
}

#[kani::proof]
#[kani::unwind(13)]
#[kani::stub(super::walk::broken, no_words)]
fn a_saved_flake_or_drop_comes_back_as_it_was() {
    if kani::any() {
        comes_back(Kind::Falling { flake: true });
    } else {
        comes_back(Kind::Falling { flake: false });
    }
}

#[kani::proof]
#[kani::unwind(13)]
#[kani::stub(super::walk::broken, no_words)]
fn a_saved_way_to_lay_a_picture_comes_back_bit_for_bit() {
    let tiles: f32 = kani::any();
    let own = match kani::any::<u8>() % 3 {
        0 => Laid::Uv,
        1 => Laid::Own(tiles),
        _ => Laid::World(tiles),
    };
    let back = again(own);
    assert!(match (own, back) {
        (Laid::Uv, Some(Laid::Uv)) => true,
        (Laid::Own(own), Some(Laid::Own(back))) => own.to_bits() == back.to_bits(),
        (Laid::World(own), Some(Laid::World(back))) => own.to_bits() == back.to_bits(),
        _ => false,
    });
}

#[kani::proof]
#[kani::unwind(13)]
#[kani::stub(super::walk::broken, no_words)]
fn a_saved_number_comes_back_bit_for_bit() {
    let (long, real, size): (u64, f64, usize) = (kani::any(), kani::any(), kani::any());
    assert!(again(long) == Some(long));
    assert!(again(real).map(f64::to_bits) == Some(real.to_bits()));
    kani::assume(size <= 1 << 31);
    assert!(again(size) == Some(size));
    let (part, tint): (f32, [u8; 4]) = (kani::any(), kani::any());
    assert!(again(part).map(f32::to_bits) == Some(part.to_bits()));
    assert!(again(tint) == Some(tint));
    let (yes, some): (bool, Option<u32>) = (kani::any(), kani::any());
    assert!(again(yes) == Some(yes) && again(some) == Some(some));
}

#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(super::walk::broken, no_words)]
fn a_list_read_from_bytes_is_never_longer_than_they_are() {
    let words: [[u8; 4]; 4] = kani::any();
    let mut by = Reader(words.iter());
    let each: usize = kani::any();
    if let Ok(many) = by.many(0, each) {
        assert!(many.checked_mul(each.max(1)).is_some_and(|all| all <= 3));
        assert!(by.0.len() == 3);
    }
}

#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(super::walk::broken, no_words)]
fn the_words_of_a_file_are_read_as_they_were_written() {
    let own: [u32; 3] = kani::any();
    let mut by = Writer(Vec::with_capacity(12));
    for mut word in own {
        assert!(by.word(&mut word).is_ok());
    }
    let (words, rest) = by.0.as_chunks::<4>();
    assert!(words.len() == 3 && rest.is_empty());
    let mut by = Reader(words.iter());
    for word in own {
        let mut read = 0;
        assert!(by.word(&mut read).is_ok() && read == word);
    }
    assert!(by.word(&mut 0).is_err());
}

#[kani::proof]
#[kani::unwind(13)]
#[kani::stub(super::walk::broken, no_words)]
fn bytes_of_another_length_or_mark_are_refused() {
    let bytes: [u8; 13] = kani::any();
    let long: usize = kani::any();
    kani::assume(long <= bytes.len());
    let own = bytes.get(..long).unwrap_or_default();
    let known = read::<u32>(MARK, own).is_ok();
    assert!(known == (long == 8 && own.starts_with(&MARK.to_le_bytes())));
}
