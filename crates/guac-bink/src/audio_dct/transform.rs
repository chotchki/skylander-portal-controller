//! The inverse transform of docs/native/bink/audio.md section 6, by the page's
//! O(N log N) route: pre-twiddle by `e^{iπk/(2N)}`, a `2N`-point inverse DFT
//! with no `1/(2N)` factor (a radix-2 complex FFT of our own), the real part
//! times `2/N`. Computed in `f64` from the `f32` coefficients and rounded to
//! `f32` once, as section 6 prescribes: the exact transform to one rounding.
//! The gap to FFmpeg is FFmpeg's own single-precision rounding, largest at a
//! track's first block's first samples; section 6 (`[probe:firstblock]`)
//! gives its size and the pass in What was checked allows for it.
//!
//! The direct sum it replaces lives only in the tests, as the check. Every
//! cosine and sine is section 6's constant, the binary64 nearest the real
//! value at the exact angle, from [`super::exact`] (AW.172), never a libm's.

use super::exact;

/// `N` coefficients in, `N` samples out, for one `N` (a power of two). Holds
/// its twiddles and its work buffers, so a block allocates nothing.
#[derive(Debug, Clone)]
pub(crate) struct Dct3 {
    n: usize,
    /// `log2(2N)`.
    bits: u32,
    /// `e^{iπk/(2N)}` for `k < N`, as (cos, sin).
    pre: Vec<(f64, f64)>,
    /// `e^{+2πi j/(2N)}` for `j < N`, as (cos, sin).
    twiddles: Vec<(f64, f64)>,
    re: Vec<f64>,
    im: Vec<f64>,
}

impl Dct3 {
    /// # Panics
    /// When `n` is not a power of two from 2 to 2048: the track parameters
    /// only ever ask for 512, 1024 or 2048, and every angle is then a whole
    /// multiple of π/4096 (audio.md section 6).
    pub(crate) fn new(n: usize) -> Self {
        assert!(
            (2..=2048).contains(&n) && n.is_power_of_two(),
            "transform size {n}"
        );
        let m = 2 * n;
        // πk/(2N) = π·(k·2048/N)/4096.
        let pre = (0..n).map(|k| exact::unit(k * (2048 / n))).collect();
        Dct3 {
            n,
            bits: m.trailing_zeros(),
            pre,
            twiddles: twiddles(m),
            re: vec![0.0; m],
            im: vec![0.0; m],
        }
    }

    /// Heap bytes [`new`](Self::new) allocates for size `n`: the two tables
    /// and the two work buffers.
    pub(crate) fn heap_bytes(n: usize) -> usize {
        let pair = std::mem::size_of::<(f64, f64)>();
        2 * n * pair + 2 * (2 * n) * std::mem::size_of::<f64>()
    }

    /// `y[n] = (2/N) Σ_k x[k] cos(π k (2n + 1) / (2N))`, in `f64`, left in
    /// the work buffer's real half: [`run`](Self::run) rounds it.
    pub(crate) fn run_f64(&mut self, x: &[f32]) -> &[f64] {
        assert_eq!(x.len(), self.n, "coefficients for another size");
        let shift = usize::BITS - self.bits;
        self.re.fill(0.0);
        self.im.fill(0.0);
        // Z[k] = X[k] e^{iπk/(2N)} for k < N and 0 above, written straight to
        // its bit-reversed place for the FFT below.
        for (k, (&xk, &(c, s))) in x.iter().zip(&self.pre).enumerate() {
            let at = k.reverse_bits() >> shift;
            let v = f64::from(xk);
            self.re[at] = v * c;
            self.im[at] = v * s;
        }
        fft_bit_reversed(&mut self.re, &mut self.im, &self.twiddles);
        let scale = 2.0 / self.n as f64;
        for v in &mut self.re[..self.n] {
            *v *= scale;
        }
        &self.re[..self.n]
    }

    /// [`run_f64`](Self::run_f64) rounded to `f32` into `y`.
    pub(crate) fn run(&mut self, x: &[f32], y: &mut [f32]) {
        let n = self.n;
        assert_eq!(y.len(), n, "samples for another size");
        let out = self.run_f64(x);
        for (dst, &v) in y.iter_mut().zip(out) {
            *dst = v as f32;
        }
    }
}

/// `e^{+2πi j/m}` for `j < m/2`, each from its own angle (no recurrence, so
/// no error builds up along the table): 2πj/m = π·(j·8192/m)/4096, `m` a
/// power of two up to 8192.
fn twiddles(m: usize) -> Vec<(f64, f64)> {
    debug_assert!(m.is_power_of_two() && m <= 8192, "twiddles for {m}");
    (0..m / 2).map(|j| exact::unit(j * (8192 / m))).collect()
}

/// `v[n] = Σ_k z[k] e^{+2πi kn/m}` in place, `m` a power of two, with the
/// input already in bit-reversed order and the output in natural order
/// (radix-2, decimation in time). `twiddles` is [`twiddles`]`(m)`.
fn fft_bit_reversed(re: &mut [f64], im: &mut [f64], twiddles: &[(f64, f64)]) {
    let m = re.len();
    debug_assert_eq!(im.len(), m);
    debug_assert_eq!(twiddles.len(), m / 2);
    let mut len = 2;
    while len <= m {
        let half = len / 2;
        let step = m / len;
        for start in (0..m).step_by(len) {
            for j in 0..half {
                let (wr, wi) = twiddles[j * step];
                let a = start + j;
                let b = a + half;
                let xr = re[b] * wr - im[b] * wi;
                let xi = re[b] * wi + im[b] * wr;
                re[b] = re[a] - xr;
                im[b] = im[a] - xi;
                re[a] += xr;
                im[a] += xi;
            }
        }
        len *= 2;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::f64::consts::{PI, TAU};

    /// The page's definition, summed directly: the check on the fast route.
    pub(crate) fn direct(x: &[f32]) -> Vec<f64> {
        let n = x.len();
        (0..n)
            .map(|i| {
                let sum: f64 = x
                    .iter()
                    .enumerate()
                    .map(|(k, &xk)| {
                        f64::from(xk) * (PI * (k * (2 * i + 1)) as f64 / (2 * n) as f64).cos()
                    })
                    .sum();
                2.0 / n as f64 * sum
            })
            .collect()
    }

    /// SplitMix64, for coefficients.
    pub(crate) struct Rng(pub u64);

    impl Rng {
        pub(crate) fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }

        /// In -1..1.
        pub(crate) fn unit(&mut self) -> f32 {
            (self.next() >> 40) as f32 / (1u64 << 23) as f32 - 1.0
        }
    }

    #[test]
    fn the_fast_route_equals_the_direct_sum_on_random_coefficients() {
        let mut rng = Rng(0xa0d1_0001);
        for n in [2usize, 4, 8, 64, 512, 1024, 2048] {
            let mut t = Dct3::new(n);
            for round in 0..3 {
                let x: Vec<f32> = (0..n).map(|_| rng.unit() * 4.0).collect();
                let want = direct(&x);
                let got = t.run_f64(&x).to_vec();
                let worst = want
                    .iter()
                    .zip(&got)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0, f64::max);
                // The page measured 2e-14 at these sizes; the sum's own
                // rounding grows with N.
                assert!(worst < 1e-12, "N {n} round {round}: {worst:e}");
                let mut y = vec![0.0f32; n];
                t.run(&x, &mut y);
                for (i, (&f, &d)) in y.iter().zip(&want).enumerate() {
                    assert_eq!(f, d as f32, "N {n} sample {i}: one rounding to f32");
                }
            }
        }
    }

    #[test]
    fn the_dc_term_is_not_halved() {
        // X[0] alone: every sample is (2/N) X[0].
        let n = 512;
        let mut x = vec![0.0f32; n];
        x[0] = 3.0;
        let mut t = Dct3::new(n);
        for &v in t.run_f64(&x) {
            assert!((v - 6.0 / 512.0).abs() < 1e-15, "{v}");
        }
    }

    #[test]
    fn a_reused_transform_forgets_the_last_block() {
        let n = 64;
        let mut rng = Rng(7);
        let a: Vec<f32> = (0..n).map(|_| rng.unit()).collect();
        let b: Vec<f32> = (0..n).map(|_| rng.unit()).collect();
        let mut t = Dct3::new(n);
        t.run_f64(&a);
        let after = t.run_f64(&b).to_vec();
        let fresh = Dct3::new(n).run_f64(&b).to_vec();
        assert_eq!(after, fresh);
    }

    #[test]
    fn the_fft_is_the_unscaled_inverse_dft() {
        // Natural-order input permuted here, against the sum itself.
        let m = 16usize;
        let mut rng = Rng(11);
        let z: Vec<(f64, f64)> = (0..m)
            .map(|_| (f64::from(rng.unit()), f64::from(rng.unit())))
            .collect();
        let bits = m.trailing_zeros();
        let (mut re, mut im) = (vec![0.0; m], vec![0.0; m]);
        for (k, &(a, b)) in z.iter().enumerate() {
            let at = k.reverse_bits() >> (usize::BITS - bits);
            re[at] = a;
            im[at] = b;
        }
        fft_bit_reversed(&mut re, &mut im, &twiddles(m));
        for n in 0..m {
            let (mut sr, mut si) = (0.0, 0.0);
            for (k, &(a, b)) in z.iter().enumerate() {
                let ang = TAU * (k * n) as f64 / m as f64;
                sr += a * ang.cos() - b * ang.sin();
                si += a * ang.sin() + b * ang.cos();
            }
            assert!((re[n] - sr).abs() < 1e-12, "re {n}");
            assert!((im[n] - si).abs() < 1e-12, "im {n}");
        }
    }

    /// 64-bit FNV-1a over bit patterns.
    fn fnv(h: &mut u64, bytes: &[u8]) {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x100_0000_01b3);
        }
    }

    /// `Q`'s 96 arguments, as section 2 makes them.
    fn q_arguments() -> impl Iterator<Item = f64> {
        (0..=crate::audio_dct::MAX_SCALE)
            .map(|i| f64::from(i as f32 * crate::audio_dct::SCALE_STEP))
    }

    /// AW.172: the constants are audio.md's, the binary64 nearest the real
    /// value, at points worked out by hand or by the page.
    #[test]
    fn the_constants_at_points_the_page_fixes() {
        let c = exact::cosines();
        assert_eq!(c[0], 1.0);
        assert_eq!(c[2048], 0.0, "cos(π/2) is 0, not the 6.1e-17 a libm gives");
        assert_eq!(c[1024].to_bits(), 0x3fe6_a09e_667f_3bcd, "√2/2");
        assert_eq!(c[1].to_bits(), 0x3fef_ffff_6216_1a34);
        assert_eq!(c[2047].to_bits(), 0x3f49_21fb_2aec_b360);
        // The quadrant identities: π, 3π/2, and 2π less a step.
        assert_eq!(exact::unit(4096), (-1.0, 0.0));
        assert_eq!(exact::unit(6144), (-0.0, -1.0));
        assert_eq!(exact::unit(8191), (c[1], -c[2047]));
        assert_eq!(exact::exp(0.0), 1.0);
        let e1 = q_arguments().nth(1).unwrap();
        assert_eq!(exact::exp(e1).to_bits(), 0x3ff2_a4a7_6abd_77f7);
    }

    /// AW.172: one hash over every constant's bits, so a moved entry fails
    /// here: the 2,049 cosines, the 96 exponentials, each transform size's
    /// pre-twiddles and twiddles (512, 1024, 2048), and `Q` at the discs'
    /// three rates. The page's part (the cosines then the exponentials) is
    /// pinned on its own too: the perf lane's `aw172/exact.py` computes it
    /// from a 110-digit table, entry by entry the nearest binary64.
    #[test]
    fn a_hash_pins_every_constants_bits() {
        let mut page = 0xcbf2_9ce4_8422_2325_u64;
        for v in exact::cosines() {
            fnv(&mut page, &v.to_bits().to_le_bytes());
        }
        for x in q_arguments() {
            fnv(&mut page, &exact::exp(x).to_bits().to_le_bytes());
        }
        assert_eq!(page, PAGE_HASH, "the page's constants moved");
        let mut all = page;
        for n in [512, 1024, 2048] {
            let t = Dct3::new(n);
            for &(c, s) in t.pre.iter().chain(&t.twiddles) {
                fnv(&mut all, &c.to_bits().to_le_bytes());
                fnv(&mut all, &s.to_bits().to_le_bytes());
            }
        }
        for rate in [32_000, 44_100, 48_000] {
            let p = crate::audio_dct::TrackParams::new(
                crate::error::Family::Bink1,
                b'i',
                rate,
                crate::audio_dct::FLAG_DCT,
                1000,
            )
            .unwrap();
            for i in 0..=crate::audio_dct::MAX_SCALE as u32 {
                fnv(&mut all, &p.scale(i).to_bits().to_le_bytes());
            }
        }
        assert_eq!(all, ALL_HASH, "a derived table moved");
    }

    const PAGE_HASH: u64 = 0xa870_d260_4fc2_ea78;
    const ALL_HASH: u64 = 0x5897_97b4_5651_c545;

    /// AW.172's dump for the offline check: every cosine and exponential as
    /// exact.py prints them (`c m bits`, `e i bits64 bits32`), compared there
    /// line by line with the 110-digit table. Writes nothing; run by hand
    /// with `--ignored --nocapture`.
    #[test]
    #[ignore = "prints the constants for the perf lane's aw172/exact.py check"]
    fn print_the_constants() {
        for (m, v) in exact::cosines().iter().enumerate() {
            println!("c {m} {:016x}", v.to_bits());
        }
        for (i, x) in q_arguments().enumerate() {
            let e = exact::exp(x);
            println!("e {i} {:016x} {:08x}", e.to_bits(), (e as f32).to_bits());
        }
    }

    #[test]
    fn heap_bytes_counts_what_new_allocates() {
        for n in [512, 2048] {
            let t = Dct3::new(n);
            let counted = t.pre.capacity() * 16
                + t.twiddles.capacity() * 16
                + (t.re.capacity() + t.im.capacity()) * 8;
            assert_eq!(Dct3::heap_bytes(n), counted);
        }
    }

    #[test]
    #[should_panic(expected = "transform size")]
    fn a_size_that_isnt_a_power_of_two_is_a_bug() {
        Dct3::new(48);
    }
}
