const MOST_IN_BLOCK: usize = 65_535;
const ADLER: u32 = 65_521;

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            (sum >> 1) ^ if sum & 1 == 1 { 0xEDB8_8320 } else { 0 }
        })
    })
}

fn chunk(name: [u8; 4], body: &[u8]) -> Option<Vec<u8>> {
    let size = u32::try_from(body.len()).ok()?.to_be_bytes();
    let named = [&name, body].concat();
    Some([&size, named.as_slice(), &crc(&named).to_be_bytes()].concat())
}

fn head(size: u16, last: bool) -> [u8; 5] {
    let ([a, b], [c, d]) = (size.to_le_bytes(), (!size).to_le_bytes());
    [u8::from(last), a, b, c, d]
}

fn unpacked(raw: &[u8]) -> Option<Vec<u8>> {
    let (mut low, mut high) = (1, 0);
    for byte in raw {
        low = (low + u32::from(*byte)) % ADLER;
        high = (high + low) % ADLER;
    }
    let mut out = vec![0x78, 0x01];
    let mut blocks = raw.chunks(MOST_IN_BLOCK).peekable();
    while let Some(block) = blocks.next() {
        let size = u16::try_from(block.len()).ok()?;
        out.extend(head(size, blocks.peek().is_none()));
        out.extend(block);
    }
    out.extend((high * 65_536 + low).to_be_bytes());
    Some(out)
}

/// A PNG file of red, green and blue from pixels of four bytes each, the last of them left out. Nothing if they are not as many as the size says.
pub fn png((width, height): (u32, u32), pixels: &[u8]) -> Option<Vec<u8>> {
    let (across, down) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
    let row = across.checked_mul(4).filter(|row| *row > 0)?;
    if down == 0 || pixels.len() != row.checked_mul(down)? {
        return None;
    }
    let mut raw = Vec::with_capacity(pixels.len());
    for row in pixels.chunks(row) {
        raw.push(0);
        for pixel in row.chunks(4) {
            raw.extend(pixel.iter().take(3));
        }
    }
    let size = [width.to_be_bytes(), height.to_be_bytes()].concat();
    let parts = [
        b"\x89PNG\r\n\x1a\n".to_vec(),
        chunk(*b"IHDR", &[&size, [8, 2, 0, 0, 0].as_slice()].concat())?,
        chunk(*b"IDAT", &unpacked(&raw)?)?,
        chunk(*b"IEND", &[])?,
    ];
    Some(parts.concat())
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
