use crate::dimension::Dimension;
use crate::kind_expr::KindExpr;
use std::fmt;

pub const GEOMETRY: &[&str] = &["Curve", "Surface", "Solid"];

/// Invariant: a `Ty::Kind` always has at least one kind factor. A kind
/// expression without one is stored as `Ty::Quantity` (use `Ty::norm`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    Quantity(Dimension),
    Kind(KindExpr),
    Geometry(String),
}

impl Ty {
    /// A single declared kind: `Ty::kind("Thickness")`.
    pub fn kind(name: &str) -> Ty {
        Ty::Kind(KindExpr::kind(name))
    }

    /// `norm(k)` (section 2.9): `Q(d)` if `k` has no kind factors.
    pub fn norm(k: KindExpr) -> Ty {
        if k.is_plain() {
            Ty::Quantity(k.residual().clone())
        } else {
            Ty::Kind(k)
        }
    }

    /// `k(τ)` (section 2.9): a quantity type read as a kind expression.
    /// `None` for geometry.
    pub fn kind_expr(&self) -> Option<KindExpr> {
        match self {
            Ty::Quantity(d) => Some(KindExpr::plain(d.clone())),
            Ty::Kind(k) => Some(k.clone()),
            Ty::Geometry(_) => None,
        }
    }

    pub fn is_quantity(&self) -> bool {
        !matches!(self, Ty::Geometry(_))
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ty::Quantity(d) => write!(f, "{d}"),
            Ty::Kind(k) => write!(f, "{k}"),
            Ty::Geometry(name) => write!(f, "{name}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_shows_dimension_or_name() {
        let volume = Ty::Quantity(Dimension::base("Length").pow(3));
        assert_eq!(volume.to_string(), "Length^3");
        assert_eq!(Ty::kind("Thickness").to_string(), "Thickness");
    }

    #[test]
    fn geometry_is_not_a_quantity() {
        assert!(Ty::kind("Thickness").is_quantity());
        assert!(!Ty::Geometry("Surface".to_string()).is_quantity());
    }

    #[test]
    fn norm_turns_a_kindless_expression_into_a_plain_quantity() {
        let t = KindExpr::kind("Thickness");
        assert_eq!(Ty::norm(t.div(&t)), Ty::Quantity(Dimension::one()));
        assert_eq!(Ty::norm(t.clone()), Ty::Kind(t));
    }
}
