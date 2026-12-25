use super::{Hemisphere, Material, PbrSurface, Rim, Stylised, Translucent, Triplanar, Water};
use crate::TextureId;

const WILD: [f32; 3] = [f32::NAN, -2.0, 3.0];
const OPEN: [f32; 3] = [0.0, -2.0, 3.0];
const LIT: [f32; 3] = [0.0, 0.0, 3.0];

fn floats(words: [u32; 32], row: usize) -> [f32; 4] {
    [0, 1, 2, 3].map(|n| f32::from_bits(words[row * 4 + n]))
}

fn rows(words: [u32; 32]) -> [[f32; 4]; 8] {
    std::array::from_fn(|row| {
        if row == 5 {
            [0.0; 4]
        } else {
            floats(words, row)
        }
    })
}

fn terms(words: [u32; 32]) -> [u32; 4] {
    [words[20], words[21], words[22], words[23]]
}

fn with([x, y, z]: [f32; 3], w: f32) -> [f32; 4] {
    [x, y, z, w]
}

#[test]
fn a_material_sets_a_bit_and_its_numbers_for_each_term_it_turns_on() {
    let hemisphere = Hemisphere {
        warm: WILD,
        cool: [0.1, 0.2, 0.3],
    };
    let rim = Rim {
        colour: WILD,
        strength: 5.0,
    };
    for on in 0..16_u32 {
        let has = |bit: u32| on / bit % 2 == 1;
        let stylised = Stylised {
            wrap: has(1).then_some(0.5),
            hemisphere: has(2).then_some(hemisphere),
            rim: has(4).then_some(rim),
            triplanar: has(8).then_some(Triplanar { tiles: 6.0 }),
        };
        let words = Material {
            colour: WILD,
            sheen: [0.4, 0.5, 0.6],
            roughness: 4.0,
            fuzz: 0.75,
            fibre: TextureId(1),
            stylised,
        }
        .uniform();
        let level = |bit, value| if has(bit) { value } else { 0.0 };
        let tint = |bit, colour| if has(bit) { colour } else { [0.0; 3] };
        let want = [
            with(OPEN, 1.0),
            [0.4, 0.5, 0.6, 0.75],
            with(tint(2, OPEN), level(1, 0.5)),
            with(tint(2, [0.1, 0.2, 0.3]), level(8, 6.0)),
            with(tint(4, OPEN), level(4, 5.0)),
            [0.0; 4],
            [0.0; 4],
            [0.0; 4],
        ];
        assert_eq!((rows(words), terms(words)), (want, [on, 0, 0, 0]));
    }
}

#[test]
fn a_pbr_surface_a_water_and_a_glass_fill_their_own_rows() {
    let surface = |hemisphere| {
        PbrSurface {
            colour: WILD,
            roughness: 0.25,
            metallic: 2.0,
            emissive: [4.0, 5.0, -6.0],
            texture: TextureId(0),
            world_tiles: 3.0,
            bump: 0.5,
            hemisphere,
        }
        .uniform()
    };
    let tinted = Hemisphere {
        warm: WILD,
        cool: [0.1, 0.2, 0.3],
    };
    for (hemisphere, warm, cool, bits) in [
        (None, [1.0; 3], [1.0; 3], 32),
        (Some(tinted), LIT, [0.1, 0.2, 0.3], 34),
    ] {
        let words = surface(hemisphere);
        let want = [
            with(LIT, 0.25),
            [0.0; 4],
            with(warm, 0.0),
            with(cool, 0.0),
            [0.0; 4],
            [0.0; 4],
            [4.0, 5.0, 0.0, 1.0],
            [3.0, 0.5, 0.0, 0.0],
        ];
        assert_eq!((rows(words), terms(words)), (want, [bits, 0, 0, 0]));
    }
    let water = Water {
        shallow: WILD,
        deep: [0.1, 0.2, 0.3],
        foam: [0.7, 0.8, 0.9],
        wave_scale: 2.0,
        wave_speed: 3.0,
        clarity: 0.5,
    }
    .uniform();
    let mut want = [[0.0; 4]; 8];
    want[0] = with(LIT, 0.08);
    want[4] = [0.0, 0.0, 0.0, 0.5];
    want[6] = [0.1, 0.2, 0.3, 2.0];
    want[7] = [0.7, 0.8, 0.9, 3.0];
    assert_eq!((rows(water), terms(water)), (want, [16, 0, 0, 0]));
    let glass = Translucent {
        colour: [0.5, -1.0, 2.0, 0.25],
        glow: [9.0, -1.0, 0.5],
        edge: 3.0,
    }
    .uniform();
    let mut want = [[0.0; 4]; 8];
    want[0] = [0.5, 0.0, 1.0, 0.25];
    want[1] = [9.0, 0.0, 0.5, 1.0];
    assert_eq!((rows(glass), terms(glass)), (want, [0; 4]));
}
