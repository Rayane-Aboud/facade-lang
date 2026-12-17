//! Values known at check time (`docs/feature-2-tolerances.md`): a nominal
//! value and the interval of every value it can take, both in SI.
//!
//! A value without a tolerance is a zero-width interval. `v ± t` is the
//! interval `[v - t, v + t]`, with nominal `v`. Arithmetic is ordinary
//! interval arithmetic, and every operation is *sound*: the result interval
//! contains every result of the operation on values from the operand
//! intervals. It can be wider than needed (the dependency problem: `x - x`
//! is `[-2t, 2t]`, not `0`), never narrower.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Value {
    /// The value with every tolerance at zero.
    pub nominal: f64,
    /// The smallest and largest values: `lo <= nominal <= hi`.
    pub lo: f64,
    pub hi: f64,
}

impl Value {
    /// An exact value: a zero-width interval.
    pub fn exact(v: f64) -> Self {
        Value {
            nominal: v,
            lo: v,
            hi: v,
        }
    }

    /// `v ± t`: widen by `|t|` on both sides.
    pub fn tolerance(self, t: f64) -> Option<Self> {
        let t = t.abs();
        Value {
            nominal: self.nominal,
            lo: self.lo - t,
            hi: self.hi + t,
        }
        .finite()
    }

    /// True if the value has no tolerance.
    pub fn is_exact(&self) -> bool {
        self.lo == self.hi
    }

    /// `None` if any bound is not finite: an overflow, or a division by zero.
    fn finite(self) -> Option<Self> {
        (self.nominal.is_finite() && self.lo.is_finite() && self.hi.is_finite()).then_some(self)
    }

    pub fn negate(self) -> Self {
        Value {
            nominal: -self.nominal,
            lo: -self.hi,
            hi: -self.lo,
        }
    }

    pub fn plus(self, o: Value) -> Option<Self> {
        Value {
            nominal: self.nominal + o.nominal,
            lo: self.lo + o.lo,
            hi: self.hi + o.hi,
        }
        .finite()
    }

    pub fn minus(self, o: Value) -> Option<Self> {
        self.plus(o.negate())
    }

    /// The smallest and largest of the four products of the bounds.
    pub fn times(self, o: Value) -> Option<Self> {
        let p = [
            self.lo * o.lo,
            self.lo * o.hi,
            self.hi * o.lo,
            self.hi * o.hi,
        ];
        Value {
            nominal: self.nominal * o.nominal,
            lo: p.iter().copied().fold(f64::INFINITY, f64::min),
            hi: p.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        }
        .finite()
    }

    /// `None` if the divisor's interval contains 0: the result is unbounded.
    pub fn over(self, o: Value) -> Option<Self> {
        self.times(o.recip()?)
    }

    fn recip(self) -> Option<Self> {
        if self.lo <= 0.0 && self.hi >= 0.0 {
            return None;
        }
        Value {
            nominal: 1.0 / self.nominal,
            lo: 1.0 / self.hi,
            hi: 1.0 / self.lo,
        }
        .finite()
    }

    /// `xⁿ`, exact for one variable: `[-1, 2]²` is `[0, 4]`, not `[-2, 4]`.
    pub fn powi(self, n: i32) -> Option<Self> {
        if n < 0 {
            return self.powi(-n)?.recip();
        }
        let (a, b) = (self.lo.powi(n), self.hi.powi(n));
        let (lo, hi) = if n % 2 == 1 || self.lo >= 0.0 {
            (a.min(b), a.max(b))
        } else if self.hi <= 0.0 {
            (b, a)
        } else {
            (0.0, a.max(b))
        };
        Value {
            nominal: self.nominal.powi(n),
            lo,
            hi,
        }
        .finite()
    }
}

/// `0.9` or `[0.898, 0.902]`, in SI.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_exact() {
            write!(f, "{}", self.nominal)
        } else {
            write!(f, "[{}, {}]", self.lo, self.hi)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn tol(v: f64, t: f64) -> Value {
        Value::exact(v).tolerance(t).unwrap()
    }

    #[test]
    fn tolerance_gives_an_interval_around_the_nominal() {
        let x = tol(1.2, 0.002);
        assert_eq!(x.nominal, 1.2);
        assert!((x.lo - 1.198).abs() < 1e-12 && (x.hi - 1.202).abs() < 1e-12);
        assert!(!x.is_exact());
    }

    #[test]
    fn stack_up_of_the_plan() {
        // 3 * panel + 2 * joint, panel = 1200 ± 2 mm, joint = 10 ± 3 mm.
        let panel = tol(1.2, 0.002);
        let joint = tol(0.010, 0.003);
        let row = Value::exact(3.0)
            .times(panel)
            .unwrap()
            .plus(Value::exact(2.0).times(joint).unwrap())
            .unwrap();
        assert!((row.nominal - 3.62).abs() < 1e-12);
        assert!((row.hi - 3.632).abs() < 1e-12);
        assert!((row.lo - 3.608).abs() < 1e-12);
    }

    #[test]
    fn the_dependency_problem() {
        // x - x is not 0: the two uses are treated as independent.
        let x = tol(1.0, 0.1);
        let d = x.minus(x).unwrap();
        assert_eq!(d.nominal, 0.0);
        assert!((d.lo + 0.2).abs() < 1e-12 && (d.hi - 0.2).abs() < 1e-12);
    }

    #[test]
    fn dividing_by_an_interval_around_zero_is_unknown() {
        assert_eq!(Value::exact(1.0).over(tol(0.0, 0.1)), None);
        assert_eq!(Value::exact(1.0).over(Value::exact(0.0)), None);
    }

    #[test]
    fn even_power_of_an_interval_around_zero() {
        let x = Value {
            nominal: 0.5,
            lo: -1.0,
            hi: 2.0,
        };
        let sq = x.powi(2).unwrap();
        assert_eq!((sq.lo, sq.hi, sq.nominal), (0.0, 4.0, 0.25));
    }

    // Soundness: every result of a point operation lies in the result interval.

    fn interval() -> impl Strategy<Value = (Value, f64)> {
        // An interval and a point t ∈ [0, 1] used to pick a value inside it.
        (-100.0..100.0f64, 0.0..10.0f64, 0.0..=1.0f64).prop_map(|(v, t, at)| (tol(v, t), at))
    }

    fn pick((x, at): (Value, f64)) -> f64 {
        x.lo + at * (x.hi - x.lo)
    }

    fn contains(r: Value, v: f64) -> bool {
        let eps = 1e-9 * (1.0 + v.abs());
        r.lo - eps <= v && v <= r.hi + eps && r.lo <= r.nominal + eps && r.nominal <= r.hi + eps
    }

    proptest! {
        #[test]
        fn add_is_sound(a in interval(), b in interval()) {
            prop_assert!(contains(a.0.plus(b.0).unwrap(), pick(a) + pick(b)));
        }

        #[test]
        fn sub_is_sound(a in interval(), b in interval()) {
            prop_assert!(contains(a.0.minus(b.0).unwrap(), pick(a) - pick(b)));
        }

        #[test]
        fn mul_is_sound(a in interval(), b in interval()) {
            prop_assert!(contains(a.0.times(b.0).unwrap(), pick(a) * pick(b)));
        }

        #[test]
        fn div_is_sound(a in interval(), b in interval()) {
            if let Some(r) = a.0.over(b.0) {
                prop_assert!(contains(r, pick(a) / pick(b)));
            }
        }

        #[test]
        fn powi_is_sound(a in interval(), n in -3..4i32) {
            if let Some(r) = a.0.powi(n) {
                prop_assert!(contains(r, pick(a).powi(n)));
            }
        }
    }
}
