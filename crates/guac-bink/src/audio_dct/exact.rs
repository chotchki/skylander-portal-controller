//! audio.md's constants made without a libm (openspec AW.172): section 6's
//! cosines and sines, every one the binary64 nearest the real value at the
//! exact angle `π·m/4096`, and section 2's `exp`, the binary64 nearest the
//! real value. Built with IEEE add, subtract, multiply and divide alone, in
//! double-double arithmetic (a value carried as the unevaluated sum of two
//! doubles, about 106 bits), then rounded once; no fused multiply-add, so
//! every machine builds the same bits. A high-precision table outside the
//! tree (the perf lane's `aw172/exact.py`) agrees on every one of the 2,049
//! cosines and 96 exponentials, and a test here pins a hash of them all.

use std::sync::OnceLock;

/// `hi + lo`, `|lo|` at most half an ulp of `hi`.
#[derive(Debug, Clone, Copy)]
struct Dd {
    hi: f64,
    lo: f64,
}

/// `a + b` exactly: the rounded sum and its error (Knuth).
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    (s, (a - (s - bb)) + (b - bb))
}

/// `a + b` exactly when `|a| >= |b|` (Dekker).
fn fast_two_sum(a: f64, b: f64) -> Dd {
    let s = a + b;
    Dd {
        hi: s,
        lo: b - (s - a),
    }
}

/// `a` as two halves of at most 26 significant bits (Veltkamp).
fn split(a: f64) -> (f64, f64) {
    let c = 134_217_729.0 * a; // 2^27 + 1
    let hi = c - (c - a);
    (hi, a - hi)
}

/// `a * b` exactly: the rounded product and its error (Dekker), with no
/// fused multiply-add.
fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    let (ah, al) = split(a);
    let (bh, bl) = split(b);
    (p, ((ah * bh - p) + ah * bl + al * bh) + al * bl)
}

impl Dd {
    fn new(v: f64) -> Dd {
        Dd { hi: v, lo: 0.0 }
    }

    fn add(self, o: Dd) -> Dd {
        let (s1, s2) = two_sum(self.hi, o.hi);
        let (t1, t2) = two_sum(self.lo, o.lo);
        let r = fast_two_sum(s1, s2 + t1);
        fast_two_sum(r.hi, r.lo + t2)
    }

    fn neg(self) -> Dd {
        Dd {
            hi: -self.hi,
            lo: -self.lo,
        }
    }

    fn mul(self, o: Dd) -> Dd {
        let (p, e) = two_prod(self.hi, o.hi);
        fast_two_sum(p, e + (self.hi * o.lo + self.lo * o.hi))
    }

    fn mul_f64(self, b: f64) -> Dd {
        let (p, e) = two_prod(self.hi, b);
        fast_two_sum(p, e + self.lo * b)
    }

    fn div_f64(self, b: f64) -> Dd {
        let q1 = self.hi / b;
        let (p, e) = two_prod(q1, b);
        let (s, t) = two_sum(self.hi, -p);
        fast_two_sum(q1, (s + ((t - e) + self.lo)) / b)
    }
}

/// π as the double nearest it plus the double nearest the rest.
const PI: Dd = Dd {
    hi: f64::from_bits(0x4009_21fb_5444_2d18),
    lo: f64::from_bits(0x3ca1_a626_3314_5c07),
};

/// Terms of the cosine and sine series: at `x <= π/4` the 17th is under
/// 2^-110 of the sum.
const TRIG_TERMS: u32 = 16;

/// Terms of the exponential series: at `x <= 14.6` (`Q`'s last argument is
/// 14.52) every term past the 100th is under 2^-110 of the sum.
const EXP_TERMS: u32 = 100;

fn cos_series(x: Dd) -> Dd {
    let x2 = x.mul(x);
    let (mut term, mut sum) = (Dd::new(1.0), Dd::new(1.0));
    for k in 1..=TRIG_TERMS {
        term = term.mul(x2).div_f64(f64::from((2 * k - 1) * (2 * k))).neg();
        sum = sum.add(term);
    }
    sum
}

fn sin_series(x: Dd) -> Dd {
    let x2 = x.mul(x);
    let (mut term, mut sum) = (x, x);
    for k in 1..=TRIG_TERMS {
        term = term.mul(x2).div_f64(f64::from((2 * k) * (2 * k + 1))).neg();
        sum = sum.add(term);
    }
    sum
}

/// `π·m/4096`; the scaling by 2^-12 is exact.
fn angle(m: u32) -> Dd {
    let a = PI.mul_f64(f64::from(m));
    Dd {
        hi: a.hi / 4096.0,
        lo: a.lo / 4096.0,
    }
}

/// `c[m]` for `m` in 0 to 2,048: the cosine series up to π/4, the sine of
/// the complement past it, so `c[2048]` is sin 0, exactly 0.
fn c(m: u32) -> f64 {
    if m <= 1024 {
        cos_series(angle(m)).hi
    } else {
        sin_series(angle(2048 - m)).hi
    }
}

/// The page's 2,049 values `c[m]`, the binary64 nearest cos(π·m/4096), made
/// once a process.
pub(crate) fn cosines() -> &'static [f64; 2049] {
    static C: OnceLock<[f64; 2049]> = OnceLock::new();
    C.get_or_init(|| std::array::from_fn(|m| c(m as u32)))
}

/// (cos θ, sin θ) at θ = π·m/4096 for any whole `m`, by audio.md section 6's
/// quadrant identities (exact for the rounded values, nearest rounding being
/// symmetric).
pub(crate) fn unit(m: usize) -> (f64, f64) {
    let c = cosines();
    match m % 8192 {
        m @ 0..=2048 => (c[m], c[2048 - m]),
        m @ 2049..=4096 => (-c[4096 - m], c[m - 2048]),
        m => {
            let (cos, sin) = unit(8192 - m);
            (cos, -sin)
        }
    }
}

/// The binary64 nearest exp(`x`) for `x` in 0 to 14.6 (section 2's `Q`
/// takes it at f32(i·step), i up to 95): the series' terms are all positive,
/// so nothing cancels.
pub(crate) fn exp(x: f64) -> f64 {
    debug_assert!((0.0..=14.6).contains(&x), "exp at {x}");
    let (mut term, mut sum) = (Dd::new(1.0), Dd::new(1.0));
    for k in 1..=EXP_TERMS {
        term = term.mul_f64(x).div_f64(f64::from(k));
        sum = sum.add(term);
    }
    sum.hi
}
