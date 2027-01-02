use super::{crc, png, unpacked};
use proptest::prelude::*;

fn number(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .fold(0, |sum, byte| sum << 8 | usize::from(*byte))
}

fn chunks(file: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    let mut rest = file.strip_prefix(b"\x89PNG\r\n\x1a\n").unwrap();
    let mut found = Vec::new();
    while !rest.is_empty() {
        let size = number(&rest[..4]);
        let (body, sum) = (&rest[4..8 + size], &rest[8 + size..12 + size]);
        assert_eq!(number(sum), usize::try_from(crc(body)).unwrap());
        found.push((body[..4].try_into().unwrap(), body[4..].to_vec()));
        rest = &rest[12 + size..];
    }
    found
}

fn packed_again(stream: &[u8]) -> Vec<u8> {
    assert_eq!(number(&stream[..2]) % 31, 0);
    let (mut rest, mut out) = (&stream[2..], Vec::new());
    loop {
        let size = number(&[rest[2], rest[1]]);
        assert_eq!(size + number(&[rest[4], rest[3]]), 0xFFFF);
        out.extend(&rest[5..5 + size]);
        let last = rest[0];
        rest = &rest[5 + size..];
        if last == 1 {
            assert_eq!(rest.len(), 4);
            return out;
        }
        assert_eq!(last, 0);
    }
}

proptest! {
    #[test]
    fn prop_a_picture_comes_back_from_its_file(
        (width, height) in (1_u32..90, 1_u32..90),
        salt in any::<u32>(),
    ) {
        let count = width * height * 4;
        let pixels = (0..count).map(|at| (at.wrapping_mul(salt) >> 11).to_le_bytes()[0]);
        let pixels: Vec<u8> = pixels.collect();
        let found = chunks(&png((width, height), &pixels).unwrap());
        let names: Vec<&[u8]> = found.iter().map(|(name, _)| name.as_slice()).collect();
        prop_assert_eq!(names, [b"IHDR", b"IDAT", b"IEND"]);
        let size = [width.to_be_bytes(), height.to_be_bytes()].concat();
        prop_assert_eq!(&found[0].1, &[size.as_slice(), &[8, 2, 0, 0, 0]].concat());
        let rows = packed_again(&found[1].1);
        let across = usize::try_from(width).unwrap();
        let wanted = pixels.chunks(across * 4).flat_map(|row| {
            let row = row.chunks(4).flat_map(|it| it[..3].to_vec());
            std::iter::once(0).chain(row)
        });
        prop_assert!(rows.into_iter().eq(wanted));
    }
}

#[test]
fn the_sums_are_those_of_the_format() {
    assert_eq!(crc(b"IEND"), 0xAE42_6082);
    assert_eq!(crc(b"123456789"), 0xCBF4_3926);
    let sum = |of: &[u8]| unpacked(of).unwrap().split_off(7 + of.len());
    assert_eq!(sum(b"Wikipedia"), 0x11E6_0398_u32.to_be_bytes());
}

#[test]
fn a_picture_of_more_than_a_block_has_as_many_as_it_needs() {
    for size in [65_535, 65_536, 131_070, 200_000] {
        let raw: Vec<u8> = (0..size).map(|at: u32| at.to_le_bytes()[0]).collect();
        let stream = unpacked(&raw).unwrap();
        assert!(packed_again(&stream) == raw, "{size}");
        assert_eq!(stream.len(), 6 + raw.len() + 5 * raw.len().div_ceil(65_535));
    }
}

#[test]
fn pixels_of_another_size_are_no_picture() {
    assert!(png((2, 1), &[0; 8]).is_some());
    for (size, bytes) in [
        ((2, 1), 7),
        ((2, 1), 12),
        ((0, 1), 0),
        ((1, 0), 0),
        ((0, 0), 0),
    ] {
        assert_eq!(png(size, &vec![0; bytes]), None, "{size:?}");
    }
    assert_eq!(png((u32::MAX, u32::MAX), &[0; 4]), None);
}
