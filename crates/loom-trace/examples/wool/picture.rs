use std::io;
use std::path::Path;

use crate::number::byte;
use crate::vector::V;

fn checksum(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |sum, b| {
        (0..8).fold(sum ^ u32::from(*b), |c, _| {
            (c >> 1) ^ if c & 1 == 1 { 0xEDB8_8320 } else { 0 }
        })
    })
}

fn chunk(name: [u8; 4], body: &[u8]) -> io::Result<Vec<u8>> {
    let size = u32::try_from(body.len()).map_err(io::Error::other)?;
    let named = [name.as_slice(), body].concat();
    Ok([
        size.to_be_bytes().as_slice(),
        &named,
        &checksum(&named).to_be_bytes(),
    ]
    .concat())
}

fn shown(light: f32) -> u8 {
    let x = (light * 0.62).max(0.0);
    let toned = ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).min(1.0);
    byte(if toned <= 0.003_130_8 {
        12.92 * toned
    } else {
        1.055 * toned.powf(1.0 / 2.4) - 0.055
    })
}

fn stored(raw: &[u8]) -> Vec<u8> {
    let (mut low, mut high) = (1_u32, 0_u32);
    for v in raw {
        low = (low + u32::from(*v)) % 65_521;
        high = (high + low) % 65_521;
    }
    let mut out = vec![0x78, 0x01];
    let mut blocks = raw.chunks(usize::from(u16::MAX)).peekable();
    while let Some(block) = blocks.next() {
        let size = u16::try_from(block.len()).unwrap_or(u16::MAX);
        out.push(u8::from(blocks.peek().is_none()));
        out.extend(size.to_le_bytes());
        out.extend((!size).to_le_bytes());
        out.extend(block);
    }
    out.extend((high << 16 | low).to_be_bytes());
    out
}

pub(crate) fn png(file: &Path, size: [u32; 2], rows: &[Vec<V>]) -> io::Result<()> {
    let row = |row: &Vec<V>| row.iter().flatten().map(|light| shown(*light)).collect();
    encoded(file, size, rows.iter().map(row))
}

pub(crate) fn encoded(
    file: &Path,
    [width, height]: [u32; 2],
    rows: impl Iterator<Item = Vec<u8>>,
) -> io::Result<()> {
    let raw: Vec<u8> = rows.flat_map(|row| [vec![0], row].concat()).collect();
    let size = [width.to_be_bytes(), height.to_be_bytes()].concat();
    let head = [size.as_slice(), &[8, 2, 0, 0, 0]].concat();
    let out = [
        b"\x89PNG\r\n\x1a\n".to_vec(),
        chunk(*b"IHDR", &head)?,
        chunk(*b"IDAT", &stored(&raw))?,
        chunk(*b"IEND", &[])?,
    ];
    std::fs::write(file, out.concat())
}

pub(crate) fn pfm(file: &Path, [width, height]: [u32; 2], rows: &[Vec<V>]) -> io::Result<()> {
    let mut out = format!("PF\n{width} {height}\n-1.0\n").into_bytes();
    let light = rows.iter().rev().flatten().flatten();
    out.extend(light.flat_map(|c| c.to_le_bytes()));
    std::fs::write(file, out)
}
