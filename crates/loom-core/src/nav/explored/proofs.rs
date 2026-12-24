use super::{CellPos, Explored, Seen};

fn any_known() -> Explored {
    let (now, before): ([u64; 2], [u64; 2]) = (kani::any(), kani::any());
    Explored {
        origin: CellPos::new(kani::any(), kani::any()),
        width: 9,
        height: 8,
        now: now.to_vec(),
        ever: vec![now[0] | before[0], now[1] | before[1]],
    }
}

fn any_cell() -> CellPos {
    CellPos::new(kani::any(), kani::any())
}

#[kani::proof]
#[kani::unwind(4)]
fn marking_a_cell_shows_that_cell_and_no_other() {
    let mut known = any_known();
    let (cell, other) = (any_cell(), any_cell());
    kani::assume(cell != other);
    let before = known.seen(other);
    let on_grid = known.slot(cell).is_some();
    known.mark(cell);
    let expected = if on_grid { Seen::Now } else { Seen::Never };
    assert_eq!(known.seen(cell), expected);
    assert_eq!(known.seen(other), before);
}

#[kani::proof]
#[kani::unwind(4)]
fn a_cell_once_seen_is_never_forgotten() {
    let mut known = any_known();
    let cell = any_cell();
    let before = known.seen(cell);
    known.now.fill(0);
    let after = known.seen(cell);
    let expected = if before == Seen::Now {
        Seen::Before
    } else {
        before
    };
    assert_eq!(after, expected);
    known.mark(any_cell());
    assert!(known.seen(cell) >= after);
    for (now, ever) in known.now.iter().zip(&known.ever) {
        assert_eq!(now & !ever, 0);
    }
}
