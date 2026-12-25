use loom_core::{LimitReached, cheapest_route, reach_within};

type Block = [i32; 3];

const DOOR: Block = [0, 0, 0];
const VAULT: Block = [3, -2, 0];
const SEALED: Block = [0, -9, 0];

fn dug(at: Block) -> bool {
    let tunnel = [[2, -1, 0], [2, -2, 0], VAULT, SEALED];
    at[1] == 0 || tunnel.contains(&at)
}

fn steps(at: Block) -> impl Iterator<Item = (Block, u32)> {
    let beside = (0..6).map(move |side| {
        let mut to = at;
        to[side / 2] += [1, -1][side % 2];
        (to, if to[1] > at[1] { 3 } else { 1 })
    });
    beside.filter(|&(to, _)| dug(to))
}

fn route(from: Block, to: Block, limit: usize) -> Result<Option<(Vec<Block>, u32)>, LimitReached> {
    let apart = |at: Block| (0..3).map(|axis| at[axis].abs_diff(to[axis])).sum();
    cheapest_route(from, to, limit, apart, steps)
}

#[test]
fn a_route_through_blocks_takes_the_shaft_and_pays_more_to_climb_back() {
    let mut way = vec![DOOR, [1, 0, 0], [2, 0, 0], [2, -1, 0], [2, -2, 0], VAULT];
    assert_eq!(route(DOOR, VAULT, 100), Ok(Some((way.clone(), 5))));
    way.reverse();
    assert_eq!(route(VAULT, DOOR, 100), Ok(Some((way, 9))));
}

#[test]
fn a_search_ends_at_its_limit_or_when_nothing_is_left_to_open() {
    assert_eq!(route(DOOR, SEALED, 500), Err(LimitReached));
    assert_eq!(reach_within(DOOR, u32::MAX, 500, steps), Err(LimitReached));
    assert_eq!(route(SEALED, DOOR, 1), Ok(None));
    assert_eq!(route(DOOR, DOOR, 0), Ok(Some((vec![DOOR], 0))));
    assert_eq!(route(DOOR, [2, 0, 0], 1), Err(LimitReached));
    let straight = vec![DOOR, [1, 0, 0], [2, 0, 0]];
    assert_eq!(route(DOOR, [2, 0, 0], 2), Ok(Some((straight, 2))));
    assert!(LimitReached.to_string().contains("limit of opened nodes"));
}
