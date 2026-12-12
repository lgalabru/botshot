//! The seeded generator behind every random draw in the practice market.
//!
//! xoshiro256** seeded through SplitMix64. Everything here is integer arithmetic, and the
//! floating-point helpers use only operations IEEE 754 rounds the same way on every machine, so a
//! seed gives the same draws everywhere.

pub(crate) struct Rng {
    s: [u64; 4],
}

impl Rng {
    /// A generator for one named stream of one seed. Separate streams keep, for example, the
    /// order-book noise from shifting the price path when either is changed.
    pub(crate) fn new(seed: u64, stream: &str) -> Self {
        let mut x = seed ^ fnv1a(stream.as_bytes());
        let mut s = [0; 4];
        for word in &mut s {
            *word = splitmix64(&mut x);
        }
        Self { s }
    }

    pub(crate) fn next_u64(&mut self) -> u64 {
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
    pub(crate) fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// Uniform on `[lo, hi)`.
    pub(crate) fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.uniform()
    }

    /// 1.0 or -1.0 with equal chance.
    pub(crate) fn sign(&mut self) -> f64 {
        if self.next_u64() >> 63 == 0 {
            1.0
        } else {
            -1.0
        }
    }

    /// An integer in `0..n`. `n` must not be 0.
    pub(crate) fn below(&mut self, n: u64) -> u64 {
        ((u128::from(self.next_u64()) * u128::from(n)) >> 64) as u64
    }

    /// Approximately standard normal: the sum of twelve uniforms, less six. It needs no
    /// logarithm or cosine, whose last bit can differ between maths libraries, and its tails
    /// stop at six standard deviations, which a game market is better off without anyway.
    pub(crate) fn normal(&mut self) -> f64 {
        let mut sum = 0.0;
        for _ in 0..12 {
            sum += self.uniform();
        }
        sum - 6.0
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
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_and_stream_always_give_the_same_draws() {
        let mut a = Rng::new(7, "trend/noise");
        let mut b = Rng::new(7, "trend/noise");
        for _ in 0..1000 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn streams_and_seeds_are_independent() {
        let first = |seed, stream| Rng::new(seed, stream).next_u64();
        assert_ne!(first(7, "trend/noise"), first(7, "trend/book"));
        assert_ne!(first(7, "trend/noise"), first(8, "trend/noise"));
    }

    #[test]
    fn draws_have_the_promised_ranges_and_moments() {
        let mut rng = Rng::new(1, "test");
        let n = 200_000;
        let (mut sum, mut sum_sq) = (0.0, 0.0);
        for _ in 0..n {
            let u = rng.uniform();
            assert!((0.0..1.0).contains(&u));
            assert!(rng.below(5) < 5);
            let z = rng.normal();
            assert!(z.abs() <= 6.0);
            sum += z;
            sum_sq += z * z;
        }
        let mean = sum / f64::from(n);
        let variance = sum_sq / f64::from(n) - mean * mean;
        assert!(mean.abs() < 0.01, "mean {mean}");
        assert!((variance - 1.0).abs() < 0.02, "variance {variance}");
    }
}
