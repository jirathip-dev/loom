use std::fmt;
use std::sync::LazyLock;

static START: LazyLock<[u32; 8]> = LazyLock::new(|| prime_root_bits(2));
static KEYS: LazyLock<[u32; 64]> = LazyLock::new(|| prime_root_bits(3));

/// What tells one run of bytes from any other: their SHA-256, so `shasum -a 256` gives the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        let (blocks, rest) = bytes.as_chunks::<64>();
        let mut state = *START;
        for block in blocks {
            mixed(&mut state, block);
        }
        let mut last = rest.to_vec();
        last.push(0x80);
        while last.len() % 64 != 56 {
            last.push(0);
        }
        let bits = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        last.extend(bits.wrapping_mul(8).to_be_bytes());
        for block in last.as_chunks::<64>().0 {
            mixed(&mut state, block);
        }
        let mut own = [0; 32];
        for (own, word) in own.as_chunks_mut::<4>().0.iter_mut().zip(state) {
            *own = word.to_be_bytes();
        }
        Self(own)
    }

    /// Reads the 64 digits that it is written as.
    #[must_use]
    pub fn read(digits: &str) -> Option<Self> {
        let (pairs, rest) = digits.as_bytes().as_chunks::<2>();
        let digit = |one: u8| match one {
            b'0'..=b'9' => Some(one - b'0'),
            b'a'..=b'f' => Some(one - b'a' + 10),
            _ => None,
        };
        let byte = |[high, low]: &[u8; 2]| Some(digit(*high)? * 16 + digit(*low)?);
        let bytes: Vec<u8> = pairs.iter().map(byte).collect::<Option<_>>()?;
        let own = bytes.try_into().ok().filter(|_| rest.is_empty());
        own.map(Self)
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

fn prime_root_bits<const N: usize>(power: u32) -> [u32; N] {
    let primes = (2_u64..).filter(|one| (2..*one).all(|by| one % by != 0));
    let mut roots = primes.map(|prime| {
        let whole = u128::from(prime) << (32 * power);
        let root = (0..36).rev().fold(0_u128, |root, bit| {
            let more = root + (1 << bit);
            if more.pow(power) <= whole { more } else { root }
        });
        u32::try_from(root % (1 << 32)).unwrap_or(0)
    });
    std::array::from_fn(|_| roots.next().unwrap_or(0))
}

#[expect(
    clippy::indexing_slicing,
    reason = "each place is 16 to 63 less at most 16, in an array of 64"
)]
fn words(block: &[u8; 64]) -> [u32; 64] {
    let mut words = [0; 64];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = u32::from_be_bytes(*bytes);
    }
    for at in 16..64 {
        let (low, high) = (words[at - 15], words[at - 2]);
        let low = low.rotate_right(7) ^ low.rotate_right(18) ^ (low >> 3);
        let high = high.rotate_right(17) ^ high.rotate_right(19) ^ (high >> 10);
        let sum = words[at - 16].wrapping_add(low);
        words[at] = sum.wrapping_add(words[at - 7]).wrapping_add(high);
    }
    words
}

#[expect(
    clippy::many_single_char_names,
    reason = "the names of the standard, FIPS 180-4"
)]
fn mixed(state: &mut [u32; 8], block: &[u8; 64]) {
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (key, word) in KEYS.iter().zip(words(block)) {
        let one = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let one = one.wrapping_add(h).wrapping_add(g ^ (e & (f ^ g)));
        let one = one.wrapping_add(*key).wrapping_add(word);
        let two = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let two = two.wrapping_add(b ^ ((a ^ b) & (b ^ c)));
        (h, g, f, e) = (g, f, e, d.wrapping_add(one));
        (d, c, b, a) = (c, b, a, one.wrapping_add(two));
    }
    for (state, more) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *state = state.wrapping_add(more);
    }
}

#[cfg(test)]
mod tests {
    use super::Fingerprint;

    #[test]
    fn a_fingerprint_is_the_sha_256_that_others_give() {
        let known = [
            (
                Vec::new(),
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                b"abc".to_vec(),
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq".to_vec(),
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
            (
                vec![b'a'; 1_000_000],
                "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0",
            ),
        ];
        for (bytes, digits) in known {
            let own = Fingerprint::of(&bytes);
            assert_eq!(own.to_string(), digits);
            assert_eq!(Fingerprint::read(digits), Some(own));
        }
    }

    #[test]
    fn what_is_no_fingerprint_is_not_read_as_one() {
        let good = Fingerprint::of(b"").to_string();
        for bad in ["", &good[1..], &good[2..], &format!("{good}00")] {
            assert_eq!(Fingerprint::read(bad), None);
        }
        assert_eq!(Fingerprint::read(&good.to_uppercase()), None);
    }
}
