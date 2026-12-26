const CELL: usize = 12;
const ART: [&str; 7] = [
    ".####.#...#..###..####..#####..####",
    "#.....#...#.#...#.#...#.#.....#....",
    "#.....#...#.#...#.#...#.#.....#....",
    ".###..#####.#####.####..####...###.",
    "....#.#...#.#...#.#.....#.........#",
    "....#.#...#.#...#.#.....#.........#",
    "####..#...#.#...#.#.....#####.####.",
];

/// A word drawn as squares, white where a letter is and clear elsewhere.
pub fn picture() -> ((u32, u32), Vec<u8>) {
    let square = |letter: char| [[255, 255, 255, if letter == '#' { 255 } else { 0 }]; CELL];
    let line = |line: &&str| line.chars().flat_map(square).collect::<Vec<_>>();
    let rows: Vec<Vec<[u8; 4]>> = ART.iter().map(line).collect();
    let pixels = rows.iter().flat_map(|row| vec![row.concat(); CELL]);
    let side = |cells: usize| u32::try_from(cells * CELL).unwrap_or(0);
    let wide = ART.first().map_or(0, |line| line.len());
    ((side(wide), side(ART.len())), pixels.flatten().collect())
}
