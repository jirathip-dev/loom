use super::{Cel, outline};
use crate::Vertex;

#[test]
fn a_cel_gives_its_numbers_in_reach() {
    let own = Cel {
        colour: [f32::NAN, -2.0, 3.0],
        shade: [f32::NAN, -2.0, 3.0],
        wrap: 2.0,
        soft: -1.0,
        shine: 4.0,
        gloss: 9.0,
        rim: f32::INFINITY,
        casts: true,
    };
    let words = own.uniform();
    let row = |n: usize| [0, 1, 2, 3].map(|k| f32::from_bits(words[n * 4 + k]));
    assert_eq!(row(0), [0.0, 0.0, 3.0, 0.0]);
    assert_eq!(row(1), [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(row(2), [4.0, 1.0, 0.0, 0.0]);
    assert_eq!(words[20..24], [256, 0, 0, 0]);
}

#[test]
fn an_outline_is_larger_and_inside_out() {
    let at = |x: f32, line: f32| Vertex {
        at: [x, 0.0, 0.0],
        normal: [0.0, 0.0, 2.0],
        uv: [0.3, line],
        colour: [9; 4],
    };
    let (larger, turned) = outline(&[at(0.0, 0.0), at(1.0, 0.5), at(2.0, 1.0)], &[0, 1, 2], 0.1);
    let out: Vec<f32> = larger.iter().map(|v| v.at[2]).collect();
    assert_eq!(out, [0.1, 0.05, 0.0]);
    assert_eq!(turned, [0, 2, 1]);
    assert!(larger.iter().all(|v| v.colour == [255, 255, 255, 9]));
}
