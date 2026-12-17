//! Design rules (`docs/feature-2-tolerances.md`): deciding a comparison
//! `l ⋈ r` on known values, at nominal and over the whole intervals.

use syntax::ast::CmpOp;

use crate::value::Value;

/// What a comparison gives on its known values (decisions K8 and K9).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    /// True for every value in the intervals.
    Holds,
    /// True at nominal, false for some value in the intervals (W0201).
    /// The pair is the worst case: the two values that break it.
    WorstCase(f64, f64),
    /// False at nominal (E0201, or E0202 with a tolerance). `everywhere`
    /// is true if it is false for every value in the intervals too.
    Fails { everywhere: bool },
}

/// Relative tolerance for comparing SI values (K8): `1000 mm` and `1 m` are
/// computed through a multiplication by 0.001, so they may differ in the
/// last bits.
const EPS: f64 = 1e-9;

/// `a ⋈ b` on two numbers, up to the relative tolerance `EPS`: values that
/// are equal up to rounding count as equal.
pub fn compare(op: CmpOp, a: f64, b: f64) -> bool {
    let eps = EPS * a.abs().max(b.abs()).max(f64::MIN_POSITIVE);
    match op {
        CmpOp::Lt => a < b - eps,
        CmpOp::Le => a <= b + eps,
        CmpOp::Gt => a > b + eps,
        CmpOp::Ge => a >= b - eps,
        CmpOp::Eq => (a - b).abs() <= eps,
    }
}

/// Decide `l ⋈ r`. For `<` and `<=` the worst case is the largest `l`
/// against the smallest `r`, and the best case the other way round; for `>`
/// and `>=` it is mirrored. For `==`, every value only matches if both
/// sides are exact.
pub fn decide(op: CmpOp, l: Value, r: Value) -> Outcome {
    let (worst, best) = match op {
        CmpOp::Lt | CmpOp::Le => ((l.hi, r.lo), (l.lo, r.hi)),
        CmpOp::Gt | CmpOp::Ge => ((l.lo, r.hi), (l.hi, r.lo)),
        CmpOp::Eq => {
            // The point of each interval farthest from the other's nominal.
            let far = |x: Value, other: f64| {
                if (x.lo - other).abs() > (x.hi - other).abs() {
                    x.lo
                } else {
                    x.hi
                }
            };
            let worst = (far(l, r.nominal), far(r, l.nominal));
            // Some value matches if the intervals overlap.
            let overlap = compare(CmpOp::Le, l.lo, r.hi) && compare(CmpOp::Le, r.lo, l.hi);
            let best = if overlap {
                (l.nominal, l.nominal)
            } else {
                worst
            };
            (worst, best)
        }
    };
    if !compare(op, l.nominal, r.nominal) {
        let everywhere = !compare(op, best.0, best.1);
        return Outcome::Fails { everywhere };
    }
    let all = match op {
        CmpOp::Eq => l.is_exact() && r.is_exact(),
        _ => compare(op, worst.0, worst.1),
    };
    if all {
        Outcome::Holds
    } else {
        Outcome::WorstCase(worst.0, worst.1)
    }
}

/// The opposite comparison, for messages: "3632 mm > 3620 mm".
pub fn negate(op: CmpOp) -> &'static str {
    match op {
        CmpOp::Lt => ">=",
        CmpOp::Le => ">",
        CmpOp::Gt => "<=",
        CmpOp::Ge => "<",
        CmpOp::Eq => "!=",
    }
}

pub fn symbol(op: CmpOp) -> &'static str {
    match op {
        CmpOp::Lt => "<",
        CmpOp::Le => "<=",
        CmpOp::Gt => ">",
        CmpOp::Ge => ">=",
        CmpOp::Eq => "==",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tol(v: f64, t: f64) -> Value {
        Value::exact(v).tolerance(t).unwrap()
    }

    fn x(v: f64) -> Value {
        Value::exact(v)
    }

    #[test]
    fn exact_values_hold_or_fail() {
        assert_eq!(decide(CmpOp::Lt, x(0.024), x(0.060)), Outcome::Holds);
        assert_eq!(
            decide(CmpOp::Lt, x(0.080), x(0.060)),
            Outcome::Fails { everywhere: true }
        );
    }

    #[test]
    fn equal_up_to_rounding() {
        // 1000 mm is computed as 1000 * 0.001.
        let a = 1000.0 * 0.001;
        assert!(compare(CmpOp::Eq, a, 1.0));
        assert!(compare(CmpOp::Le, a, 1.0) && compare(CmpOp::Ge, a, 1.0));
        assert!(!compare(CmpOp::Lt, a, 1.0) && !compare(CmpOp::Gt, a, 1.0));
    }

    #[test]
    fn stack_up_holds_at_nominal_only() {
        // Row [3.608, 3.632] (nominal 3.620) in a bay [3.620, 3.630] (3.625).
        let row = Value {
            nominal: 3.620,
            lo: 3.608,
            hi: 3.632,
        };
        let bay = tol(3.625, 0.005);
        match decide(CmpOp::Le, row, bay) {
            Outcome::WorstCase(l, r) => {
                assert!((l - 3.632).abs() < 1e-12 && (r - 3.620).abs() < 1e-12);
            }
            other => panic!("expected a worst case, got {other:?}"),
        }
    }

    #[test]
    fn fails_everywhere_or_only_at_nominal() {
        assert_eq!(
            decide(CmpOp::Le, tol(4.0, 0.01), tol(3.0, 0.01)),
            Outcome::Fails { everywhere: true }
        );
        // False at nominal, but true for some values: still a failure.
        assert_eq!(
            decide(CmpOp::Le, tol(3.01, 0.05), tol(3.0, 0.05)),
            Outcome::Fails { everywhere: false }
        );
    }

    #[test]
    fn greater_than_is_mirrored() {
        // thickness > 6 mm with thickness = 7 ± 2 mm: worst case 5 mm.
        assert_eq!(
            decide(CmpOp::Gt, tol(0.007, 0.002), x(0.006)),
            Outcome::WorstCase(0.005, 0.006)
        );
    }

    #[test]
    fn equality_with_a_tolerance_is_never_guaranteed() {
        assert!(matches!(
            decide(CmpOp::Eq, tol(1.0, 0.1), x(1.0)),
            Outcome::WorstCase(..)
        ));
        assert_eq!(decide(CmpOp::Eq, x(1.0), x(1.0)), Outcome::Holds);
        assert_eq!(
            decide(CmpOp::Eq, tol(1.0, 0.1), x(2.0)),
            Outcome::Fails { everywhere: true }
        );
    }
}
