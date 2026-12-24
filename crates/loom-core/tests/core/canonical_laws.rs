use std::collections::BTreeMap;

use loom_core::{CanonicalError, canonical};
use serde::ser::{Error as _, SerializeMap, Serializer};
use serde::{Serialize, Serialize as Value};

fn bytes<T: Value + ?Sized>(value: &T) -> Vec<u8> {
    let mut out = vec![0xEE];
    canonical(value, &mut out).unwrap();
    assert_eq!(out.remove(0), 0xEE, "bytes are appended");
    out
}

fn text(s: &str) -> Vec<u8> {
    [&u64::try_from(s.len()).unwrap().to_le_bytes(), s.as_bytes()].concat()
}

struct Raw(&'static [u8]);

impl Serialize for Raw {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(self.0)
    }
}

#[derive(Serialize)]
struct Unit;

#[derive(Serialize)]
struct Wrapped(u16);

#[derive(Serialize)]
struct Pair(u8, u16);

#[derive(Serialize)]
struct Named {
    a: u8,
    b: Option<u16>,
}

#[derive(Serialize)]
enum Shape {
    Dot,
    Disc(u16),
    Line(u8, u8),
    Box { w: u8, h: u8 },
}

#[test]
fn numbers_are_fixed_width_little_endian_and_floats_are_their_bits() {
    assert_eq!(bytes(&true), [1]);
    assert_eq!(bytes(&false), [0]);
    assert_eq!(bytes(&-2_i8), [0xFE]);
    assert_eq!(bytes(&-2_i16), [0xFE, 0xFF]);
    assert_eq!(bytes(&0x0102_0304_i32), [4, 3, 2, 1]);
    assert_eq!(bytes(&-3_i64), (-3_i64).to_le_bytes());
    assert_eq!(bytes(&-4_i128), (-4_i128).to_le_bytes());
    assert_eq!(bytes(&0xA5_u8), [0xA5]);
    assert_eq!(bytes(&0x0102_u16), [2, 1]);
    assert_eq!(bytes(&0x0102_0304_u32), [4, 3, 2, 1]);
    assert_eq!(bytes(&0x0102_0304_0506_0708_u64), [8, 7, 6, 5, 4, 3, 2, 1]);
    assert_eq!(bytes(&(7_u128 << 90)), (7_u128 << 90).to_le_bytes());
    assert_eq!(bytes(&1.5_f32), 0x3FC0_0000_u32.to_le_bytes());
    assert_eq!(bytes(&-0.0_f64), 0x8000_0000_0000_0000_u64.to_le_bytes());
    assert_eq!(bytes(&'é'), 0xE9_u32.to_le_bytes());
}

#[test]
fn every_length_comes_before_its_contents_and_fixed_shapes_carry_none() {
    assert_eq!(bytes("héy"), text("héy"));
    assert_eq!(
        bytes(&Raw(&[9, 8])),
        [&2_u64.to_le_bytes()[..], &[9, 8]].concat()
    );
    assert_eq!(bytes(&[1_u8, 2][..]), [2, 0, 0, 0, 0, 0, 0, 0, 1, 2]);
    assert_eq!(
        bytes(&BTreeMap::from([(3_u8, true), (4, false)])),
        [2, 0, 0, 0, 0, 0, 0, 0, 3, 1, 4, 0]
    );
    assert_eq!(bytes(&None::<u8>), [0]);
    assert_eq!(bytes(&Some(5_u8)), [1, 5]);
    assert_eq!(bytes(&()), [0_u8; 0]);
    assert_eq!(bytes(&Unit), [0_u8; 0]);
    assert_eq!(bytes(&Wrapped(1)), [1, 0]);
    assert_eq!(bytes(&(1_u8, 2_u16)), [1, 2, 0]);
    assert_eq!(bytes(&Pair(1, 2)), [1, 2, 0]);
    assert_eq!(bytes(&Named { a: 1, b: Some(2) }), [1, 1, 2, 0]);
}

#[test]
fn a_variant_is_its_name_then_its_contents() {
    assert_eq!(bytes(&Shape::Dot), text("Dot"));
    assert_eq!(bytes(&Shape::Disc(3)), [text("Disc"), vec![3, 0]].concat());
    assert_eq!(
        bytes(&Shape::Line(4, 5)),
        [text("Line"), vec![4, 5]].concat()
    );
    assert_eq!(
        bytes(&Shape::Box { w: 6, h: 7 }),
        [text("Box"), vec![6, 7]].concat()
    );
}

#[test]
fn no_value_of_a_type_is_the_start_of_another() {
    let mut all = Vec::new();
    for a in ["", "a", "ab", "b"] {
        for b in ["", "a", "ba", "b"] {
            for list in [vec![], vec![None], vec![Some(0_u8)], vec![None, Some(1)]] {
                all.push(bytes(&(a, b, list)));
            }
        }
    }
    for (i, one) in all.iter().enumerate() {
        for other in &all[i + 1..] {
            assert!(!one.starts_with(other) && !other.starts_with(one));
        }
    }
}

struct Endless(bool);

impl Serialize for Endless {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0 {
            serializer.serialize_map(None)?.end()
        } else {
            serializer.collect_seq((0..3_u8).filter(|n| *n > 0))
        }
    }
}

struct Refusing;

impl Serialize for Refusing {
    fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        Err(S::Error::custom("no form"))
    }
}

#[test]
fn what_has_no_canonical_bytes_is_refused_by_name() {
    for value in [Endless(false), Endless(true)] {
        let refused = canonical(&value, &mut Vec::new());
        assert_eq!(refused, Err(CanonicalError::Unsized));
    }
    let refused = canonical(&(1_u8, Some(Refusing)), &mut Vec::new());
    assert_eq!(refused, Err(CanonicalError::Custom("no form".to_owned())));
    assert_eq!(
        CanonicalError::Unsized.to_string(),
        "a sequence or map of unknown length has no canonical form"
    );
    assert_eq!(
        CanonicalError::Custom("no form".to_owned()).to_string(),
        "no form"
    );
}
