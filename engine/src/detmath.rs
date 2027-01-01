//! Maths that gives the same bits on every platform.
//!
//! `f64::sin` and friends call the platform's C library, and the last digit differs between Windows, Linux, macOS and
//! WebAssembly. A run must replay the same everywhere, so the simulation uses these versions, which are built only
//! from `+ - * /` and `sqrt` (exactly rounded by IEEE 754).

use std::f64::consts::{FRAC_PI_2, LN_2, PI};

/// Remaining part of pi/2 after `FRAC_PI_2`.
const FRAC_PI_2_TAIL: f64 = 6.123_233_995_736_766e-17;

/// `x + x^3*s + ...` with `1/n!` steps: alternating series in `-x*x`, good to the last bits for `|x| <= pi/4`.
fn series(first: f64, x2: f64, start: u32) -> f64 {
    let mut term = first;
    let mut terms = [0.0; 10];
    for (i, t) in terms.iter_mut().enumerate() {
        let n = start + 2 * i as u32;
        term *= -x2 / f64::from((n + 1) * (n + 2));
        *t = term;
    }
    // Smallest first, so rounding does not pile up.
    terms.iter().rev().sum::<f64>() + first
}

/// `(sin x, cos x)` for angles of ordinary size.
pub fn sin_cos(x: f64) -> (f64, f64) {
    if !x.is_finite() {
        return (f64::NAN, f64::NAN);
    }
    let n = (x / FRAC_PI_2).round();
    let r = (x - n * FRAC_PI_2) - n * FRAC_PI_2_TAIL;
    let (s, c) = (series(r, r * r, 1), series(1.0, r * r, 0));
    match n.rem_euclid(4.0) as u8 {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

pub fn sin(x: f64) -> f64 {
    sin_cos(x).0
}

pub fn cos(x: f64) -> f64 {
    sin_cos(x).1
}

/// Length of `(x, y)`, as the game computes it.
pub fn hypot(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

fn atan(x: f64) -> f64 {
    // Halve the angle three times, then a short series.
    let mut t = x;
    for _ in 0..3 {
        t /= 1.0 + (1.0 + t * t).sqrt();
    }
    let t2 = t * t;
    let sum = (0..14).rev().fold(0.0, |acc, k| 1.0 / f64::from(2 * k + 1) - t2 * acc);
    8.0 * t * sum
}

pub fn atan2(y: f64, x: f64) -> f64 {
    if x == 0.0 && y == 0.0 {
        return 0.0;
    }
    if y.abs() > x.abs() {
        return FRAC_PI_2.copysign(y) - atan(x / y);
    }
    let a = atan(y / x);
    if x > 0.0 {
        a
    } else if y >= 0.0 {
        a + PI
    } else {
        a - PI
    }
}

pub fn exp(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > 709.0 {
        return f64::INFINITY;
    }
    if x < -708.0 {
        return 0.0;
    }
    let k = (x / LN_2).round();
    let r = x - k * LN_2;
    let sum = (1..=18).rev().fold(1.0, |acc, n| 1.0 + r / f64::from(n) * acc);
    sum * f64::from_bits(((1023 + k as i64) as u64) << 52)
}

/// Natural logarithm of a normal positive number.
pub fn ln(x: f64) -> f64 {
    if x <= 0.0 || !x.is_finite() {
        return if x == 0.0 { f64::NEG_INFINITY } else if x > 0.0 { x } else { f64::NAN };
    }
    let bits = x.to_bits();
    let mut e = ((bits >> 52) as i64 - 1023) as f64;
    let mut m = f64::from_bits((bits & ((1 << 52) - 1)) | (1023 << 52));
    if m > std::f64::consts::SQRT_2 {
        m /= 2.0;
        e += 1.0;
    }
    let s = (m - 1.0) / (m + 1.0);
    let s2 = s * s;
    let sum = (0..14).rev().fold(0.0, |acc, k| 1.0 / f64::from(2 * k + 1) + s2 * acc);
    e * LN_2 + 2.0 * s * sum
}

pub fn powf(x: f64, p: f64) -> f64 {
    if p == 0.0 { 1.0 } else { exp(p * ln(x)) }
}

/// A list index from a 64-bit random number. `r as usize % len` would drop the top half on 32-bit WebAssembly.
#[inline]
pub fn pick(r: u64, len: usize) -> usize {
    (r % len as u64) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detmath_matches_the_real_functions() {
        let near = |a: f64, b: f64, what: &str| assert!((a - b).abs() <= 1e-14 * b.abs().max(1.0), "{what}: {a} vs {b}");
        for i in -4000..=4000 {
            let x = f64::from(i) * 0.0137;
            let (s, c) = sin_cos(x);
            near(s, x.sin(), "sin");
            near(c, x.cos(), "cos");
            near(exp(x), x.exp(), "exp");
            if x > 0.0 {
                near(ln(x), x.ln(), "ln");
                near(powf(x, 0.37), x.powf(0.37), "powf");
            }
            for y in [-7.5, -1.0, -1e-9, 0.0, 0.3, 42.0] {
                near(atan2(y, x), y.atan2(x), "atan2");
                near(hypot(x, y), x.hypot(y), "hypot");
            }
        }
    }

    /// Exact bits, so any platform that differs fails here.
    #[test]
    fn test_detmath_bits_are_pinned() {
        let bits = [sin(1.0), cos(2.0), sin(-123.456), atan2(1.0, 2.0), atan2(-3.0, -0.5), exp(-0.7), ln(10.0), hypot(0.1, 0.7)].map(f64::to_bits);
        let pinned: [u64; 8] = [
            4605754516372524270, 13824540291724702213, 4605416443612343961, 4602023952714414927,
            13833868857301516404, 4602617305474356546, 4612367379483415829, 4604544271217802188,
        ];
        assert_eq!(bits, pinned);
    }

    #[test]
    fn test_pick_uses_all_64_bits() {
        assert_eq!(pick(0x1_0000_0003, 7), (0x1_0000_0003u64 % 7) as usize);
        assert_ne!(pick(0x1_0000_0003, 7), (0x1_0000_0003u64 as u32 % 7) as usize);
    }
}
