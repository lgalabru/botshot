//! Small things several modules need: timestamps, seeds, ranking.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

/// RFC 3339 UTC with milliseconds, as the contract's `Iso` strings are written. Fixed width, so
/// two of them compare in time order as text.
pub fn iso(time: SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    let seconds = since.as_secs();
    let millis = since.subsec_millis();
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

pub fn now_iso() -> String {
    iso(SystemTime::now())
}

/// Days since 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// A 64-bit seed derived from a parent seed and a label, by SHA-256. Used for every seed below a
/// stage's: market seed *i* of a heat, seed A of a pairing.
pub fn derive_seed(parent: u64, label: &str) -> u64 {
    let mut hasher = Sha256::new();
    hasher.update(parent.to_le_bytes());
    hasher.update(label.as_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&digest[..8]);
    u64::from_le_bytes(bytes)
}

/// A seed from text, for the `seed` setting that makes a match repeat.
pub fn seed_from_text(text: &str) -> u64 {
    derive_seed(0, text)
}

/// A seed from the system's random source.
pub fn random_seed() -> u64 {
    let mut bytes = [0u8; 8];
    // If the operating system cannot supply randomness nothing secure can run; a fixed seed
    // would silently make every match alike, so this is treated as fatal.
    getrandom::fill(&mut bytes).expect("the system's random source");
    u64::from_le_bytes(bytes)
}

/// A small deterministic generator for shuffles and scripted behaviour. Not for secrets.
#[derive(Debug, Clone)]
pub struct SplitMix(u64);

impl SplitMix {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform below `n` (n > 0), without modulo bias.
    pub fn below(&mut self, n: u64) -> u64 {
        let zone = u64::MAX - u64::MAX % n;
        loop {
            let value = self.next_u64();
            if value < zone {
                return value % n;
            }
        }
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i as u64 + 1) as usize;
            items.swap(i, j);
        }
    }
}

/// Standard competition ranks ("1, 1, 3") for values where higher is better. Equal values share
/// a rank.
pub fn competition_ranks(values: &[f64]) -> Vec<u32> {
    values
        .iter()
        .map(|value| 1 + values.iter().filter(|other| *other > value).count() as u32)
        .collect()
}

/// Ranks for pairs compared on the first value, then the second; higher is better.
pub fn competition_ranks_by(keys: &[(f64, f64)]) -> Vec<u32> {
    keys.iter()
        .map(|key| {
            1 + keys
                .iter()
                .filter(|other| other.0 > key.0 || (other.0 == key.0 && other.1 > key.1))
                .count() as u32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_are_rfc3339_utc() {
        assert_eq!(iso(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
        let leap_day = UNIX_EPOCH + Duration::from_millis(951_782_400_123);
        assert_eq!(iso(leap_day), "2000-02-29T00:00:00.123Z");
        let late = UNIX_EPOCH + Duration::from_secs(1_797_033_599);
        assert_eq!(iso(late), "2026-12-11T23:59:59.000Z");
    }

    #[test]
    fn derived_seeds_differ_by_label_and_repeat() {
        assert_eq!(derive_seed(7, "run 1"), derive_seed(7, "run 1"));
        assert_ne!(derive_seed(7, "run 1"), derive_seed(7, "run 2"));
        assert_ne!(derive_seed(7, "run 1"), derive_seed(8, "run 1"));
    }

    #[test]
    fn ties_share_a_rank_and_the_next_rank_skips() {
        assert_eq!(competition_ranks(&[0.1, 0.3, 0.1, -0.2]), vec![2, 1, 2, 4]);
        assert_eq!(
            competition_ranks_by(&[(3.0, 0.1), (3.0, 0.2), (5.0, -1.0), (3.0, 0.1)]),
            vec![3, 2, 1, 3]
        );
    }

    #[test]
    fn a_shuffle_is_a_permutation_and_repeats_from_its_seed() {
        let mut a: Vec<u32> = (0..20).collect();
        let mut b = a.clone();
        SplitMix::new(9).shuffle(&mut a);
        SplitMix::new(9).shuffle(&mut b);
        assert_eq!(a, b);
        let mut sorted = a.clone();
        sorted.sort();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>());
    }
}
