use std::error::Error;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use crate::vector::V;
use crate::wool::{Fibres, POINTS, packed};

const NUMBERS: usize = POINTS * 4 + 3;
const BYTES: usize = NUMBERS * 4;

pub(crate) struct Given {
    path: PathBuf,
    file: File,
    pub(crate) count: usize,
}

fn counted(bytes: u64) -> Result<usize, String> {
    let each = u64::try_from(BYTES).map_err(|e| e.to_string())?;
    if bytes == 0 || !bytes.is_multiple_of(each) {
        return Err(format!(
            "{bytes} bytes are not whole fibres of {NUMBERS} numbers"
        ));
    }
    usize::try_from(bytes / each).map_err(|e| e.to_string())
}

fn parsed(mut from: impl Read, count: usize) -> Result<Fibres, String> {
    let mut fibres = Fibres {
        points: Vec::with_capacity(count * POINTS),
        colours: Vec::with_capacity(count),
    };
    let mut row = [0; BYTES];
    for _ in 0..count {
        from.read_exact(&mut row).map_err(|e| e.to_string())?;
        let (numbers, _) = row.as_chunks::<4>();
        let mut own = [0.0; NUMBERS];
        for (own, bytes) in own.iter_mut().zip(numbers) {
            *own = f32::from_le_bytes(*bytes);
        }
        if !own.iter().all(|n| n.is_finite()) {
            return Err("a fibre has a number that is not finite".into());
        }
        let (points, colour) = own.as_chunks::<4>();
        fibres.points.extend(points);
        let colour = V::try_from(colour).map_err(|e| e.to_string())?;
        fibres.colours.push(packed(colour));
    }
    Ok(fibres)
}

impl Given {
    fn open(path: PathBuf) -> Result<Self, String> {
        let told = |why: String| format!("{}: {why}", path.display());
        let file = File::open(&path).map_err(|e| told(e.to_string()))?;
        let about = file.metadata().map_err(|e| told(e.to_string()))?;
        let count = counted(about.len()).map_err(told)?;
        Ok(Self { path, file, count })
    }

    pub(crate) fn read(self) -> Result<Fibres, String> {
        parsed(BufReader::new(self.file), self.count)
            .map_err(|why| format!("{}: {why}", self.path.display()))
    }
}

pub(crate) fn found(from: &Path) -> Result<[Given; 2], Box<dyn Error>> {
    let one = |ball: &str| Given::open(from.join(ball).with_extension("fibres"));
    Ok([one("left")?, one("right")?])
}

#[cfg(test)]
mod tests {
    use super::{BYTES, Given, NUMBERS, counted, found, parsed};
    use crate::tests::words;
    use crate::wool::POINTS;
    use crate::woolly;
    use loom_trace::wgpu::Limits;
    use std::fs::File;
    use std::path::PathBuf;

    fn bytes(numbers: &[f32]) -> Vec<u8> {
        numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
    }

    fn folder(name: &str) -> PathBuf {
        let own = format!("loom-wool-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(own);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn plain_numbers_are_fibres_of_fifteen_points_and_a_colour() {
        let mut numbers: Vec<f32> = (0..126_u8).map(f32::from).collect();
        numbers[123..].copy_from_slice(&[1.0, 0.25, 0.0]);
        let fibres = parsed(&*bytes(&numbers), 2).unwrap();
        assert_eq!(fibres.points.len(), 2 * POINTS);
        assert_eq!(fibres.points[POINTS], [63.0, 64.0, 65.0, 66.0]);
        assert_eq!(fibres.colours[1].to_le_bytes(), [255, 128, 0, 0]);
    }

    #[test]
    fn numbers_that_are_no_whole_fibres_are_refused() {
        let whole = bytes(&[0.5; NUMBERS]);
        let long = u64::try_from(whole.len()).unwrap();
        assert_eq!(counted(long), Ok(1));
        assert_eq!(counted(3 * long), Ok(3));
        assert!(counted(long - 4).is_err() && counted(long + 1).is_err());
        assert!(counted(0).is_err());
        assert!(parsed(&*whole, 1).is_ok() && parsed(&whole[1..], 1).is_err());
        assert!(parsed(&*bytes(&[f32::NAN; NUMBERS]), 1).is_err());
    }

    #[test]
    fn files_with_too_many_fibres_are_refused_before_they_are_read() {
        let folder = folder("too-many");
        let few = bytes(&[0.5; NUMBERS]);
        let many = u64::try_from(BYTES).unwrap() << 32;
        for large in ["left", "right"] {
            for ball in ["left", "right"] {
                std::fs::write(folder.join(ball).with_extension("fibres"), &few).unwrap();
            }
            let file = File::create(folder.join(large).with_extension("fibres")).unwrap();
            file.set_len(many).unwrap();
            let mut ask = words(&format!("from={}", folder.display())).unwrap();
            let why = woolly(&mut ask, &Limits::default())
                .unwrap_err()
                .to_string();
            assert!(
                why.contains("4294967296 fibres a ball are too many"),
                "{why}"
            );
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_file_that_grows_after_it_was_counted_is_read_no_further() {
        let folder = folder("grows");
        let path = folder.join("left.fibres");
        std::fs::write(&path, bytes(&[0.5; NUMBERS])).unwrap();
        let given = Given::open(path.clone()).unwrap();
        std::fs::write(&path, bytes(&[0.5; 3 * NUMBERS])).unwrap();
        assert_eq!(given.read().unwrap().colours.len(), 1);
        assert!(found(&folder).is_err(), "the right ball has no file");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
