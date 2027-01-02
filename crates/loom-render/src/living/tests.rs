use super::{Flesh, Hair};
use crate::TextureId;

const WILD: [f32; 3] = [f32::NAN, -2.0, 3.0];

fn rows(words: [u32; 32]) -> [[f32; 4]; 4] {
    std::array::from_fn(|row| [0, 1, 2, 3].map(|n| f32::from_bits(words[row * 4 + n])))
}

#[test]
fn skin_gives_its_numbers_in_reach_and_says_that_it_is_skin() {
    let own = Flesh {
        colour: WILD,
        scatter: WILD,
        roughness: 2.0,
        oil: 0.25,
        pores: TextureId(0),
        tiles: 7.0,
        depth: 0.5,
    };
    let words = own.uniform();
    let wanted = [
        [0.0, 0.0, 3.0, 1.0],
        [0.0, 0.0, 1.5, 0.25],
        [0.0, 0.0, 0.0, 0.5],
        [0.0, 0.0, 0.0, 7.0],
    ];
    assert_eq!(rows(words), wanted);
    assert_eq!(
        words[16..],
        [[0; 4], [64, 0, 0, 0], [0; 4], [0; 4]].concat()
    );
}

#[test]
fn hair_gives_its_numbers_in_reach_and_says_that_it_is_hair() {
    let own = Hair {
        colour: WILD,
        roughness: -1.0,
        shine: 4.0,
    };
    let words = own.uniform();
    let wanted = [
        [0.0, 0.0, 3.0, 0.0],
        [0.0, 0.0, 0.0, 4.0],
        [0.0; 4],
        [0.0; 4],
    ];
    assert_eq!(rows(words), wanted);
    assert_eq!(
        words[16..],
        [[0; 4], [128, 0, 0, 0], [0; 4], [0; 4]].concat()
    );
}
