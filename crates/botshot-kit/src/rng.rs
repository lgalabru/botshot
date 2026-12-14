//! The seeded generator behind `ctx.rng(label)`.
//!
//! xoshiro256** seeded through SplitMix64, as in the practice market. Integer arithmetic only,
//! and the floating-point helpers use operations IEEE 754 rounds the same way everywhere, so a
//! seed gives the same draws on every machine and a stage can be re-run exactly.

/// A deterministic generator for one named stream. Not for secrets.
#[derive(Debug, Clone)]
pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    /// The stream `label` of `seed`. Separate labels give independent streams, so drawing more
    /// from one (say, the coin) never shifts another (say, the house's bets).
    pub fn new(seed: u64, label: &str) -> Self {
        let mut x = seed ^ fnv1a(label.as_bytes());
        let mut s = [0; 4];
        for word in &mut s {
            *word = splitmix64(&mut x);
        }
        Self { s }
    }

    /// The stream a stage's `ctx.rng(label)` returns: the match's stage seed, the stage, the
    /// label.
    pub fn for_stage(seed: u64, stage: u32, label: &str) -> Self {
        let mut x = seed ^ u64::from(stage).wrapping_mul(0xA24B_AED4_963E_E407);
        Self::new(splitmix64(&mut x), label)
    }

    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    /// Uniform on `[0, 1)`, with 53 bits of precision.
    pub fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// Uniform on `[lo, hi)`.
    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.uniform()
    }

    /// An integer in `0..n`; 0 when `n` is 0.
    pub fn below(&mut self, n: u64) -> u64 {
        ((u128::from(self.next_u64()) * u128::from(n)) >> 64) as u64
    }

    /// Approximately standard normal: the sum of twelve uniforms, less six, as the exchange
    /// draws it. No logarithm or cosine, whose last bit can differ between maths libraries.
    pub fn normal(&mut self) -> f64 {
        let mut sum = 0.0;
        for _ in 0..12 {
            sum += self.uniform();
        }
        sum - 6.0
    }

    /// True with probability `p`.
    pub fn chance(&mut self, p: f64) -> bool {
        self.uniform() < p
    }

    /// One item, or `None` from an empty slice.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        if items.is_empty() {
            None
        } else {
            items.get(self.below(items.len() as u64) as usize)
        }
    }

    /// Shuffles in place (Fisher–Yates).
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i as u64 + 1) as usize;
            items.swap(i, j);
        }
    }
}

fn splitmix64(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xCBF2_9CE4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_stage_and_label_give_the_same_draws() {
        let draws = |seed, stage, label| {
            let mut rng = Rng::for_stage(seed, stage, label);
            (0..8).map(|_| rng.next_u64()).collect::<Vec<_>>()
        };
        assert_eq!(draws(7, 0, "coin"), draws(7, 0, "coin"));
        assert_ne!(draws(7, 0, "coin"), draws(7, 1, "coin"));
        assert_ne!(draws(7, 0, "coin"), draws(7, 0, "house"));
        assert_ne!(draws(7, 0, "coin"), draws(8, 0, "coin"));
    }

    #[test]
    fn helpers_stay_in_range() {
        let mut rng = Rng::new(1, "x");
        for _ in 0..1000 {
            let u = rng.uniform();
            assert!((0.0..1.0).contains(&u));
            assert!(rng.below(6) < 6);
            let r = rng.range(-2.0, 3.0);
            assert!((-2.0..3.0).contains(&r));
        }
        assert_eq!(rng.below(0), 0);
        assert!(rng.pick::<u8>(&[]).is_none());
        let mut items = [1, 2, 3, 4, 5];
        rng.shuffle(&mut items);
        let mut sorted = items;
        sorted.sort();
        assert_eq!(sorted, [1, 2, 3, 4, 5]);
    }
}
