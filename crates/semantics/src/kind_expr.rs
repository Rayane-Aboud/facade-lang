//! Kind expressions (`docs/feature-1-dimensions.md`, section 2.9): a product
//! of declared kinds with integer exponents, times a plain dimension.
//!
//! ```text
//! k ::= K₁^e₁ · K₂^e₂ · … · Kₙ^eₙ · d
//! ```
//!
//! Built exactly like `Dimension`, so kind expressions form a free abelian
//! group too (decision K4). `Force * LeverArm` is the kind `LeverArm` with
//! the residual dimension `Force`; a plain `Q(d)` is the kind expression with
//! no kind factors.

use std::collections::BTreeMap;
use std::fmt;

use crate::dimension::Dimension;

/// Invariant, as for `Dimension`: no kind exponent is zero, so equal kind
/// expressions are stored the same way and `==` means "same kind".
///
/// `name` is only a display label: the name of a named product (`Torque`)
/// when the expression equals one (decision K6). It is ignored by `==`.
#[derive(Debug, Clone)]
pub struct KindExpr {
    kinds: BTreeMap<String, i32>,
    residual: Dimension,
    name: Option<String>,
}

impl PartialEq for KindExpr {
    fn eq(&self, other: &Self) -> bool {
        self.kinds == other.kinds && self.residual == other.residual
    }
}

impl Eq for KindExpr {}

impl KindExpr {
    /// A plain quantity: no kind factors, only the dimension `d`.
    pub fn plain(d: Dimension) -> Self {
        KindExpr {
            kinds: BTreeMap::new(),
            residual: d,
            name: None,
        }
    }

    /// A declared kind with exponent 1: `KindExpr::kind("Thickness")`.
    pub fn kind(name: &str) -> Self {
        KindExpr {
            kinds: BTreeMap::from([(name.to_string(), 1)]),
            residual: Dimension::one(),
            name: None,
        }
    }

    /// The kind factors and their exponents, none of them zero.
    pub fn kinds(&self) -> &BTreeMap<String, i32> {
        &self.kinds
    }

    /// The plain part `d`.
    pub fn residual(&self) -> &Dimension {
        &self.residual
    }

    /// No kind factors: the expression means a plain `Q(d)`.
    pub fn is_plain(&self) -> bool {
        self.kinds.is_empty()
    }

    /// The name of a single declared kind (`Thickness`, exponent 1, no
    /// residual), the case handled by the kind tree of section 2.4.
    pub fn single(&self) -> Option<&str> {
        match (self.kinds.iter().next(), self.kinds.len()) {
            (Some((k, 1)), 1) if self.residual.is_dimensionless() => Some(k),
            _ => None,
        }
    }

    /// The same expression, displayed with a name (decision K6).
    pub fn named(mut self, name: Option<String>) -> Self {
        self.name = name;
        self
    }

    /// `kⁿ`: multiply every exponent by `n`. `k⁰` is the plain `1`.
    pub fn pow(&self, n: i32) -> KindExpr {
        if n == 0 {
            return KindExpr::plain(Dimension::one());
        }
        KindExpr {
            kinds: self.kinds.iter().map(|(k, e)| (k.clone(), e * n)).collect(),
            residual: self.residual.pow(n),
            name: None,
        }
    }

    pub fn inv(&self) -> KindExpr {
        self.pow(-1)
    }

    /// `k₁ · k₂`: add the kind exponents (removing zeros), multiply residuals.
    pub fn mul(&self, other: &KindExpr) -> KindExpr {
        let mut kinds = self.kinds.clone();
        for (k, e) in &other.kinds {
            let sum = kinds.get(k).copied().unwrap_or(0) + e;
            if sum == 0 {
                kinds.remove(k);
            } else {
                kinds.insert(k.clone(), sum);
            }
        }
        KindExpr {
            kinds,
            residual: &self.residual * &other.residual,
            name: None,
        }
    }

    /// `k₁ / k₂ = k₁ · k₂⁻¹`.
    pub fn div(&self, other: &KindExpr) -> KindExpr {
        self.mul(&other.inv())
    }

    /// `dim(k) = d · dim(K₁)^e₁ · … · dim(Kₙ)^eₙ`, given the dimension of
    /// each declared kind. A group homomorphism onto dimensions.
    pub fn dim(&self, kind_dim: impl Fn(&str) -> Option<Dimension>) -> Option<Dimension> {
        let mut d = self.residual.clone();
        for (k, e) in &self.kinds {
            d = &d * &kind_dim(k)?.pow(*e);
        }
        Some(d)
    }
}

/// `Torque` for a named product; otherwise `BayWidth^2 * FloorHeight`, with
/// the residual last (`Force * LeverArm` prints as `LeverArm * Force`
/// unless it is named).
impl fmt::Display for KindExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = &self.name {
            return write!(f, "{name}");
        }
        let mut parts: Vec<String> = self
            .kinds
            .iter()
            .map(|(k, e)| match e {
                1 => k.clone(),
                _ => format!("{k}^{e}"),
            })
            .collect();
        if !self.residual.is_dimensionless() || parts.is_empty() {
            parts.push(self.residual.to_string());
        }
        write!(f, "{}", parts.join(" * "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn length() -> Dimension {
        Dimension::base("Length")
    }

    /// `dim` of the kinds used in these tests: all lengths, `Count` is `1`.
    fn kind_dim(k: &str) -> Option<Dimension> {
        match k {
            "Count" => Some(Dimension::one()),
            _ => Some(length()),
        }
    }

    #[test]
    fn laundering_cancels_back_to_the_first_kind() {
        // (inset * thickness) / thickness = inset: the K4 example.
        let inset = KindExpr::kind("Inset");
        let thickness = KindExpr::kind("Thickness");
        let k = inset.mul(&thickness).div(&thickness);
        assert_eq!(k, inset);
        assert_eq!(k.single(), Some("Inset"));
    }

    #[test]
    fn display_lists_kinds_then_residual() {
        let bay = KindExpr::kind("BayWidth");
        let storey = KindExpr::kind("FloorHeight");
        let volume = bay.pow(2).mul(&storey);
        assert_eq!(volume.to_string(), "BayWidth^2 * FloorHeight");
        let force = Dimension::base("Force");
        let torque = KindExpr::kind("LeverArm").mul(&KindExpr::plain(force));
        assert_eq!(torque.to_string(), "LeverArm * Force");
        assert_eq!(
            torque.clone().named(Some("Torque".into())).to_string(),
            "Torque"
        );
        assert_eq!(KindExpr::plain(Dimension::one()).to_string(), "1");
    }

    #[test]
    fn the_name_is_ignored_by_equality() {
        let k = KindExpr::kind("LeverArm");
        assert_eq!(k.clone().named(Some("Arm".into())), k);
    }

    #[test]
    fn single_needs_exponent_one_and_no_residual() {
        assert_eq!(KindExpr::kind("Thickness").pow(2).single(), None);
        let with_residual = KindExpr::kind("Thickness").mul(&KindExpr::plain(length()));
        assert_eq!(with_residual.single(), None);
    }

    #[test]
    fn dimension_of_a_kind_expression() {
        let k = KindExpr::kind("Thickness")
            .pow(2)
            .mul(&KindExpr::kind("Count"))
            .mul(&KindExpr::plain(length().inv()));
        assert_eq!(k.dim(kind_dim), Some(length()));
    }

    // The group laws and the homomorphism, on random kind expressions

    const KINDS: &[&str] = &["Thickness", "Inset", "Span", "Count"];
    const BASES: &[&str] = &["Length", "Mass", "Time"];

    fn kind_expr() -> impl Strategy<Value = KindExpr> {
        let kinds = prop::collection::btree_map(prop::sample::select(KINDS), -3..4i32, 0..3);
        let bases = prop::collection::btree_map(prop::sample::select(BASES), -3..4i32, 0..3);
        (kinds, bases).prop_map(|(kinds, bases)| {
            let k = kinds
                .into_iter()
                .fold(KindExpr::plain(Dimension::one()), |k, (n, e)| {
                    k.mul(&KindExpr::kind(n).pow(e))
                });
            bases.into_iter().fold(k, |k, (b, e)| {
                k.mul(&KindExpr::plain(Dimension::base(b).pow(e)))
            })
        })
    }

    proptest! {
        #[test]
        fn mul_is_associative(a in kind_expr(), b in kind_expr(), c in kind_expr()) {
            prop_assert_eq!(a.mul(&b).mul(&c), a.mul(&b.mul(&c)));
        }

        #[test]
        fn mul_is_commutative(a in kind_expr(), b in kind_expr()) {
            prop_assert_eq!(a.mul(&b), b.mul(&a));
        }

        #[test]
        fn plain_one_is_the_identity(a in kind_expr()) {
            prop_assert_eq!(a.mul(&KindExpr::plain(Dimension::one())), a);
        }

        #[test]
        fn inverse_cancels(a in kind_expr()) {
            prop_assert_eq!(a.mul(&a.inv()), KindExpr::plain(Dimension::one()));
        }

        #[test]
        fn dim_is_a_homomorphism(a in kind_expr(), b in kind_expr()) {
            let both = a.mul(&b).dim(kind_dim).unwrap();
            let separately = &a.dim(kind_dim).unwrap() * &b.dim(kind_dim).unwrap();
            prop_assert_eq!(both, separately);
        }
    }
}
