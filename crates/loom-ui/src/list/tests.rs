use std::cell::Cell;
use std::cmp::Ordering;

use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Line(u8, bool);

impl Row for Line {
    type Key = u8;
    fn key(&self) -> u8 {
        self.0
    }
    fn gone(self) -> Self {
        Self(self.0, false)
    }
}

fn lines(ids: impl IntoIterator<Item = u8>) -> Vec<Line> {
    ids.into_iter().map(|id| Line(id, true)).collect()
}

fn of(count: u8) -> List<Line> {
    let mut list = List::new(8);
    list.replace(lines(0..count));
    list
}

#[test]
fn keys_and_the_wheel_move_any_list_as_a_plain_one_moves() {
    for count in [0_u8, 1, 5, 8, 9, 13, 20] {
        let mut list = of(count);
        let end = (isize::from(count) - 1).max(0);
        let below = (isize::from(count) - 8).max(0);
        let (mut row, mut first, mut quarters) = (0_isize, 0_isize, 0_i8);
        for turn in 0..400_u16 {
            let bits = turn.wrapping_mul(40_503) >> 5;
            if bits.is_multiple_of(2) {
                let by = isize::try_from(bits / 2 % 7).unwrap_or(0) - 3;
                list.step(by);
                row = (row + by).clamp(0, end);
                first = first.clamp((row - 7).max(0), row);
            } else {
                let spun = i8::try_from(bits / 2 % 25).unwrap_or(0) - 12;
                let spun = spun.clamp(-4, 4).min(i8::try_from(count).unwrap_or(0) * 4);
                let spun = spun.max(i8::try_from(count).unwrap_or(0) * -4);
                list.scroll(f32::from(spun) / 4.0);
                quarters += spun;
                first = (first + isize::from(quarters / 4)).clamp(0, below);
                quarters %= 4;
                row = row.clamp(first, first + 7).min(end);
            }
            let now = [list.first(), list.row()].map(isize::try_from);
            assert_eq!(now, [Ok(first), Ok(row)], "{count} rows");
        }
    }
}

#[test]
fn no_row_moves_when_others_go_and_come() {
    let mut list = List::new(3);
    list.settle(lines([1, 2, 3, 4]));
    list.step(3);
    assert_eq!((list.first(), list.row()), (1, 3));
    list.settle(lines([9, 4, 1, 3]));
    let gone = Line(2, false);
    let held = [
        Line(1, true),
        gone,
        Line(3, true),
        Line(4, true),
        Line(9, true),
    ];
    assert_eq!(list.rows(), held);
    assert_eq!((list.first(), list.row()), (1, 3));
    let seen: Vec<_> = list.in_sight().collect();
    assert_eq!(seen, [(1, &gone), (2, &Line(3, true)), (3, &Line(4, true))]);
}

#[test]
fn a_shorter_list_keeps_its_choice_in_sight() {
    let mut list = of(12);
    list.step(11);
    list.replace(lines(0..3));
    assert_eq!((list.first(), list.row()), (0, 2));
    list.replace(Vec::new());
    assert_eq!((list.first(), list.row()), (0, 0));
    assert_eq!(list.choose(None), None);
}

#[test]
fn a_choice_is_the_row_that_was_pressed_or_the_one_chosen_before() {
    let mut list = of(12);
    assert_eq!(list.choose(Some(4)), Some(&Line(4, true)));
    assert_eq!(list.choose(None), Some(&Line(4, true)));
    assert_eq!(list.choose(Some(99)), Some(&Line(11, true)));
}

#[test]
fn a_broken_or_endless_wheel_ends_and_a_list_shows_at_least_one_row() {
    let mut list = List::new(0);
    list.replace(lines(0..5));
    assert_eq!(list.in_sight().count(), 1);
    list.scroll(f32::NAN);
    list.scroll(f32::INFINITY);
    assert_eq!(list.first(), 0);
    list.scroll(f32::MAX);
    assert_eq!((list.first(), list.row()), (4, 4));
    list.scroll(f32::MIN);
    assert_eq!((list.first(), list.row()), (0, 0));
}

#[test]
fn a_choice_out_of_sight_is_scrolled_to_and_stays() {
    let mut list = List::new(3);
    list.replace(lines(0..12));
    for (row, first) in [(11, 9), (10, 9), (2, 2), (5, 3)] {
        assert_eq!(list.choose(Some(row)), lines(0..12).get(row));
        assert_eq!((list.first(), list.row()), (first, row));
        list.scroll(0.0);
        assert_eq!((list.first(), list.row()), (first, row), "a still wheel");
    }
}

#[test]
fn a_wheel_goes_as_far_as_it_is_told_in_a_long_list_and_keeps_the_rest() {
    let mut list = List::new(8);
    list.replace((0..100_000).collect::<Vec<u32>>());
    list.scroll(70_000.75);
    assert_eq!((list.first(), list.row()), (70_000, 70_000));
    list.scroll(0.25);
    assert_eq!(list.first(), 70_001);
    list.scroll(-70_000.5);
    assert_eq!((list.first(), list.row()), (1, 8));
    list.scroll(-0.5);
    assert_eq!(list.first(), 0);
}

#[test]
fn parts_of_a_line_add_up_to_whole_ones_whatever_comes_between() {
    for (parts, rows) in [
        (&[0.4, 8.0, 0.6][..], 9),
        (&[0.6, 5_000.0, 0.4], 5_001),
        (&[0.9, 0.1], 1),
        (&[0.1, 8.0, 0.2, 0.7], 9),
        (&[0.1; 1_000], 100),
        (&[1.0 / 3.0; 300], 100),
        (&[0.9, 70.0, 0.09], 70),
        (&[0.99, 0.0, 0.0], 0),
    ] {
        let mut list = List::new(8);
        list.replace(vec![(); 20_000]);
        list.scroll(10_000.0);
        for part in parts {
            list.scroll(*part);
        }
        assert_eq!(list.first(), 10_000 + rows, "down {rows}");
        for part in parts {
            list.scroll(-part);
        }
        assert_eq!(list.first(), 10_000, "and back");
        for part in parts {
            list.scroll(-part);
        }
        assert_eq!(list.first(), 10_000 - rows, "up {rows}");
    }
}

#[test]
fn rows_with_one_key_are_matched_in_turn_and_the_rest_come_last_in_order() {
    let mut list = List::new(3);
    list.settle(lines([5, 7, 5]));
    list.settle(vec![
        Line(8, true),
        Line(5, false),
        Line(6, true),
        Line(5, true),
        Line(5, false),
    ]);
    let held = [
        Line(5, false),
        Line(7, false),
        Line(5, true),
        Line(8, true),
        Line(6, true),
        Line(5, false),
    ];
    assert_eq!(list.rows(), held);
}

struct Counted<'a>(u32, &'a Cell<u64>);

struct CountedKey<'a>(u32, &'a Cell<u64>);

impl Ord for CountedKey<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.1.set(self.1.get() + 1);
        self.0.cmp(&other.0)
    }
}

impl PartialOrd for CountedKey<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for CountedKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for CountedKey<'_> {}

impl<'a> Row for Counted<'a> {
    type Key = CountedKey<'a>;
    fn key(&self) -> CountedKey<'a> {
        CountedKey(self.0, self.1)
    }
    fn gone(self) -> Self {
        self
    }
}

#[test]
fn a_long_list_settles_without_comparing_every_row_with_every_other() {
    const ROWS: u32 = 10_000;
    let compared = Cell::new(0);
    let mut list = List::new(8);
    list.replace((0..ROWS).map(|id| Counted(id, &compared)).collect());
    list.settle((0..ROWS).rev().map(|id| Counted(id, &compared)).collect());
    assert!(list.rows().iter().map(|row| row.0).eq(0..ROWS));
    let each = compared.get() / u64::from(ROWS);
    assert!(each < 200, "{each} comparisons a row");
}
