use std::error::Error;
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

pub(crate) const SAMPLES: u32 = 320;
pub(crate) const GRAIN: f32 = 0.2;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Price(u128);

impl fmt::Display for Price {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{:03}", self.0 / 1000, self.0 % 1000)
    }
}

impl FromStr for Price {
    type Err = String;

    fn from_str(word: &str) -> Result<Self, String> {
        let (whole, part) = word.split_once('.').unwrap_or((word, "0"));
        let digits = |own: &str| !own.is_empty() && own.bytes().all(|own| own.is_ascii_digit());
        let given = digits(whole) && digits(part) && part.len() <= 3;
        let all = format!("{whole}{part:0<3}").parse().ok();
        all.filter(|_| given)
            .map(Self)
            .ok_or_else(|| format!("{word} is no number of nanoseconds, as 100.4 or 100.417"))
    }
}

pub(crate) struct Cost {
    pub samples: f64,
    pub price: Price,
}

pub(crate) fn cost(
    took: Duration,
    samples: u64,
    [width, height]: [u32; 2],
) -> Result<Cost, Box<dyn Error>> {
    if samples == 0 {
        return Err("no sample was taken".into());
    }
    let [low, high] = [samples & u64::from(u32::MAX), samples >> 32];
    let [low, high] = [low, high].map(|half| u32::try_from(half).map_or(0.0, f64::from));
    let all = high * 4_294_967_296.0 + low;
    Ok(Cost {
        samples: all / (f64::from(width) * f64::from(height)),
        price: Price((took.as_nanos() * 1000).div_ceil(u128::from(samples))),
    })
}

const LAST: u64 = 1 << 16;
const PICOSECONDS_A_MINUTE: u128 = 60_000_000_000_000;

pub(crate) fn most(
    minutes: u64,
    frames: u64,
    size: [u64; 2],
    measured: &[Price],
) -> Result<u64, Box<dyn Error>> {
    let Price(dearest) = measured.iter().max().ok_or("no shot was measured")?;
    let one = [frames, size[0], size[1]].map(u128::from);
    let one = one
        .iter()
        .try_fold(*dearest, |all, n| all.checked_mul(*n))
        .filter(|one| *one > 0);
    let time = u128::from(minutes) * PICOSECONDS_A_MINUTE;
    let most = one.map(|one| u64::try_from(time / one).map_or(LAST, |most| most.min(LAST)));
    most.filter(|most| *most > 0)
        .ok_or_else(|| "no whole number of samples fits these numbers".into())
}

#[cfg(test)]
mod tests {
    use super::{Price, cost, most};
    use std::time::Duration;

    #[test]
    fn the_most_samples_fill_the_time_of_a_film_of_any_length_and_size() {
        let given = |minutes, frames, size, measured: &[u128]| {
            let measured: Vec<_> = measured.iter().map(|own| Price(1000 * own)).collect();
            most(minutes, frames, size, &measured).map_err(|why| why.to_string())
        };
        assert_eq!(given(600, 720, [1920, 1080], &[125]), Ok(192));
        assert_eq!(given(600, 720, [1920, 1080], &[60, 125, 90]), Ok(192));
        assert_eq!(given(600, 1440, [1920, 1080], &[125]), Ok(96));
        assert_eq!(given(600, 720, [3840, 2160], &[125]), Ok(48));
        for minutes in [600, u64::MAX] {
            let most = given(minutes, 1, [8, 8], &[1]);
            assert_eq!(most, Ok(65_536), "as many as add up");
        }
        for (minutes, frames, size, measured) in [
            (1, 720, [1920, 1080], [125].as_slice()),
            (600, 0, [1920, 1080], &[125]),
            (600, 720, [1920, 1080], &[0]),
            (600, 720, [1920, 1080], &[]),
            (600, u64::MAX, [1920, 1080], &[125]),
            (600, u64::MAX, [u64::MAX; 2], &[125]),
        ] {
            assert!(given(minutes, frames, size, measured).is_err());
        }
    }

    #[test]
    fn a_sample_costs_its_share_of_all_that_were_taken_however_unevenly() {
        let taken: [u32; 4] = [32, 32, 32, 34];
        let all = taken.iter().map(|own| u64::from(*own)).sum();
        let own = cost(Duration::from_micros(13), all, [2, 2]).unwrap();
        assert!((own.samples - 32.5).abs() < 1e-12, "{}", own.samples);
        assert_eq!(own.price, Price(100_000));
        let took = Duration::from_millis(6500);
        let many = cost(took, 6_500_000_000, [20_000, 10_000]).unwrap();
        assert!((many.samples - 32.5).abs() < 1e-12, "{}", many.samples);
        assert_eq!(many.price, Price(1000));
        assert!(cost(took, 0, [2, 2]).is_err());
    }

    #[test]
    fn a_price_is_read_as_it_was_printed_and_never_less_than_was_measured() {
        let price = |nanoseconds, samples| {
            let own = cost(Duration::from_nanos(nanoseconds), samples, [1, 1]);
            own.unwrap().price
        };
        for (own, words) in [
            (price(1004, 10), "100.400"),
            (price(100, 3), "33.334"),
            (price(1, 1_000_000), "0.001"),
        ] {
            assert_eq!(own.to_string(), words);
            assert_eq!(words.parse(), Ok(own));
        }
        assert_eq!("125".parse(), Ok(Price(125_000)));
        assert_eq!("100.4".parse(), Ok(Price(100_400)));
        for broken in [
            "", ".", "1.", ".5", "-1", "+1", "1.+5", "1.2345", "1e3", "NaN",
        ] {
            assert!(broken.parse::<Price>().is_err(), "{broken} was taken");
        }
    }
}
