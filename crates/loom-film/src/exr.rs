#[cfg(kani)]
mod proofs;

const START: [u8; 8] = [0x76, 0x2f, 0x31, 0x01, 2, 0, 0, 0];
const WINDOWS: [&[u8]; 2] = [b"dataWindow", b"displayWindow"];

fn word<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let end = rest.iter().position(|byte| *byte == 0)?;
    let (word, after) = rest.split_at_checked(end)?;
    *rest = after.get(1..)?;
    Some(word)
}

fn number(rest: &mut &[u8]) -> Option<u32> {
    let (own, after) = rest.split_first_chunk()?;
    *rest = after;
    Some(u32::from_le_bytes(*own))
}

fn window(mut value: &[u8]) -> Option<(u32, u32)> {
    let mut next = || number(&mut value);
    let (left, top, right, bottom) = (next()?, next()?, next()?, next()?);
    let side = |last: u32| i32::try_from(last).ok()?.checked_add(1)?.try_into().ok();
    ((left, top) == (0, 0)).then_some((side(right)?, side(bottom)?))
}

/// The width and height that the start of an EXR image says it has. `None` if it is no single flat image, or if it does not show all that it holds from its top left, as each image of a master does.
#[must_use]
pub fn exr_size(image: &[u8]) -> Option<(u32, u32)> {
    let mut rest = image.strip_prefix(&START)?;
    let mut found = [None; 2];
    loop {
        let name = word(&mut rest)?;
        if name.is_empty() {
            break;
        }
        word(&mut rest)?;
        let long = usize::try_from(number(&mut rest)?).ok()?;
        let (value, after) = rest.split_at_checked(long)?;
        rest = after;
        for (known, found) in WINDOWS.iter().zip(&mut found) {
            if *known == name && found.replace(window(value)?).is_some() {
                return None;
            }
        }
    }
    let [held, shown] = found;
    held.filter(|_| held == shown)
}

#[cfg(test)]
mod tests {
    use super::exr_size;

    fn image(parts: &[(&str, [u32; 4])]) -> Vec<u8> {
        let mut own = vec![0x76, 0x2f, 0x31, 0x01, 2, 0, 0, 0];
        own.extend(b"compression\0compression\0\x01\0\0\0\x03");
        for (name, value) in parts {
            own.extend(name.as_bytes());
            own.extend(b"\0box2i\0\x10\0\0\0");
            own.extend(value.iter().flat_map(|side| side.to_le_bytes()));
        }
        own.extend(b"\0the pixels");
        own
    }

    #[test]
    fn an_image_says_its_own_size_and_any_other_file_none() {
        let (held, shown) = ("dataWindow", "displayWindow");
        let wide = [0, 0, 639, 359];
        let good = image(&[(held, wide), (shown, wide)]);
        assert_eq!(exr_size(&good), Some((640, 360)));
        let tall = [0, 0, 359, 639];
        assert_eq!(
            exr_size(&image(&[(shown, tall), (held, tall)])),
            Some((360, 640))
        );
        for bad in [
            &[(held, wide)][..],
            &[(shown, wide)],
            &[(held, wide), (shown, tall)],
            &[(held, wide), (shown, wide), (held, wide)],
            &[(held, [1, 0, 639, 359]), (shown, [1, 0, 639, 359])],
            &[
                (held, [0, 0, u32::MAX, 359]),
                (shown, [0, 0, u32::MAX, 359]),
            ],
        ] {
            assert_eq!(exr_size(&image(bad)), None, "{bad:?}");
        }
        for end in 0..good.len() - "\0the pixels".len() {
            assert_eq!(exr_size(&good[..end]), None, "{end}");
        }
        let mut parts = good;
        parts[5] = 0x10;
        assert_eq!(exr_size(&parts), None, "an image of many parts");
    }
}
