//! Functions that give the same bits on every platform.
//!
//! The four operations and the square root are exact everywhere. Sines and the like
//! come from the system library and differ in the last digit, which is enough to pull
//! two machines playing the same match apart. Everything here is built from exact steps.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

/// Value of `c[0] + c[1] x + c[2] x² + …`.
fn poly(x: f64, c: &[f64]) -> f64 {
    c.iter().rev().fold(0.0, |sum, k| sum * x + k)
}

/// Sine and cosine of an angle up to an eighth of a turn, by their series.
fn small(x: f64) -> (f64, f64) {
    let s = x * x;
    let sin = [
        1.0,
        -1.0 / 6.0,
        1.0 / 120.0,
        -1.0 / 5040.0,
        1.0 / 362_880.0,
        -1.0 / 39_916_800.0,
    ];
    let cos = [
        1.0,
        -1.0 / 2.0,
        1.0 / 24.0,
        -1.0 / 720.0,
        1.0 / 40_320.0,
        -1.0 / 3_628_800.0,
        1.0 / 479_001_600.0,
    ];
    (x * poly(s, &sin), poly(s, &cos))
}

pub fn sin_cos(angle: f32) -> (f32, f32) {
    let x = f64::from(angle);
    let quarters = (x / FRAC_PI_2).round();
    let (sin, cos) = small(x - quarters * FRAC_PI_2);
    let (sin, cos) = match (quarters as i64).rem_euclid(4) {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    };
    (sin as f32, cos as f32)
}

pub fn cos(angle: f32) -> f32 {
    sin_cos(angle).1
}

pub fn atan2(y: f32, x: f32) -> f32 {
    // Adding zero drops the sign of a zero, which `min` and `max` may choose freely.
    let (y, x) = (f64::from(y) + 0.0, f64::from(x) + 0.0);
    let (long, short) = (x.abs().max(y.abs()), x.abs().min(y.abs()));
    if long == 0.0 {
        return 0.0;
    }
    // The series is quick only for small slopes, so steep ones are turned back by 45°.
    let slope = short / long;
    let (base, t) = if slope > 0.414 {
        (FRAC_PI_4, (slope - 1.0) / (slope + 1.0))
    } else {
        (0.0, slope)
    };
    let mut series = [0.0; 14];
    for (n, c) in series.iter_mut().enumerate() {
        let sign = if n % 2 == 0 { 1.0 } else { -1.0 };
        *c = sign / (2 * n + 1) as f64;
    }
    let mut angle = base + t * poly(t * t, &series);
    if y.abs() > x.abs() {
        angle = FRAC_PI_2 - angle;
    }
    if x < 0.0 {
        angle = PI - angle;
    }
    (if y < 0.0 { -angle } else { angle }) as f32
}

pub fn hypot(x: f32, y: f32) -> f32 {
    let (x, y) = (f64::from(x), f64::from(y));
    (x * x + y * y).sqrt() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_good_as_the_library() {
        let mut worst = [0.0f64; 4];
        for i in -200_000..=200_000 {
            let a = i as f32 * 0.000_37;
            let (s, c) = sin_cos(a);
            worst[0] = worst[0].max((f64::from(s) - f64::from(a).sin()).abs());
            worst[1] = worst[1].max((f64::from(c) - f64::from(a).cos()).abs());
            let (x, y) = (c * (1.0 + a.abs()), s * (1.0 + a.abs()));
            let angle = f64::from(y).atan2(f64::from(x));
            worst[2] = worst[2].max((f64::from(atan2(y, x)) - angle).abs());
            let far = f64::from(x).hypot(f64::from(y));
            worst[3] = worst[3].max(((f64::from(hypot(x, y)) - far) / far).abs());
        }
        println!("EXACT worst errors: sin, cos, atan2, hypot {worst:?}");
        assert!(worst.iter().all(|&e| e < 1.5e-7), "{worst:?}");
    }

    #[test]
    fn corners() {
        use std::f32::consts;
        assert_eq!(atan2(0.0, 0.0), 0.0);
        assert_eq!(atan2(0.0, 1.0), 0.0);
        assert_eq!(atan2(0.0, -1.0), consts::PI);
        assert_eq!(atan2(-0.0, -1.0), consts::PI);
        assert_eq!(atan2(1.0, 0.0), consts::FRAC_PI_2);
        assert_eq!(atan2(-1.0, 0.0), -consts::FRAC_PI_2);
        assert_eq!(atan2(1.0, 1.0), consts::FRAC_PI_4);
        assert_eq!(hypot(3.0, -4.0), 5.0);
        assert_eq!(sin_cos(0.0), (0.0, 1.0));
    }

    /// Nothing in the rules may call the system library again.
    #[test]
    fn the_rules_use_nothing_else() {
        const BANNED: [&str; 21] = [
            "sin", "cos", "tan", "sin_cos", "asin", "acos", "atan", "atan2", "sinh", "cosh",
            "tanh", "exp", "exp2", "ln", "log2", "log10", "powf", "powi", "hypot", "cbrt",
            "mul_add",
        ];
        fn scan(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                if path.is_dir() {
                    if name != "tests" {
                        scan(&path, found);
                    }
                } else if name != "exact.rs" {
                    let text = std::fs::read_to_string(&path).unwrap();
                    for f in BANNED {
                        for call in [format!(".{f}("), format!("f32::{f}"), format!("f64::{f}")] {
                            if text.contains(&call) {
                                found.push(format!("{name}: {call}"));
                            }
                        }
                    }
                }
            }
        }
        let mut found = Vec::new();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        scan(&src, &mut found);
        assert!(found.is_empty(), "{found:?}");
    }
}
