//! The signature Σ (`docs/feature-1-dimensions.md`, sections 2 and 3.1): the
//! global declarations `dimension`, `unit`, `kind` and `extern`, and the
//! relations on types that use them: `dim`, subtyping `<:` and join `⊔`.

use std::collections::{BTreeMap, HashMap, HashSet};

use diagnostics::{Diagnostic, Span};
use syntax::ast::{
    Decl, DeclKind, KindDef, Name, Product, ProductKind, Quantity, Type, TypeKind, UnitDef,
};

use crate::dimension::Dimension;
use crate::kind_expr::KindExpr;
use crate::types::{GEOMETRY, Ty};

/// A unit `(d, s)`: a dimension and its scale to SI (section 2.3).
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    pub dimension: Dimension,
    pub scale: f64,
}

/// The type of an `extern` function: `(σ₁, …, σₙ) → σ`.
#[derive(Debug, Clone, PartialEq)]
pub struct Extern {
    pub params: Vec<Ty>,
    pub result: Ty,
}

#[derive(Debug, Default)]
pub struct Signature {
    dimensions: HashMap<String, Dimension>,
    units: HashMap<String, Unit>,
    /// Base dimensions that already have their base unit (at most one each).
    has_base_unit: HashSet<String>,
    /// Each kind and its parent: another kind, or a plain `Q(d)`.
    kinds: HashMap<String, Ty>,
    /// Named products (decision K6): `Torque` for `Force * LeverArm`.
    named: HashMap<String, KindExpr>,
    externs: HashMap<String, Extern>,
}

impl Signature {
    /// Add one declaration to Σ. Value declarations (`param`, `let`) and
    /// Feature 3 (`component`, `plan`) are not part of Σ and are ignored.
    pub fn declare(&mut self, decl: &Decl, diags: &mut Vec<Diagnostic>) {
        match &decl.kind {
            DeclKind::Dimension { name, definition } => {
                if !self.is_new_type_name(name, diags) {
                    return;
                }
                let dimension = match definition {
                    None => Some(Dimension::base(&name.text)),
                    Some(p) => self.product_dimension(p, diags),
                };
                if let Some(d) = dimension {
                    self.dimensions.insert(name.text.clone(), d);
                }
            }
            DeclKind::Unit { name, definition } => self.declare_unit(name, definition, diags),
            DeclKind::Kind { name, definition } => {
                if !self.is_new_type_name(name, diags) {
                    return;
                }
                match definition {
                    KindDef::Parent(parent) => {
                        if let Some(parent) = self.kind_parent(parent, diags) {
                            self.kinds.insert(name.text.clone(), parent);
                        }
                    }
                    KindDef::Product(p) => self.declare_named(name, p, diags),
                }
            }
            DeclKind::Extern {
                name,
                params,
                result,
            } => {
                if self.externs.contains_key(&name.text) {
                    duplicate(name, diags);
                    return;
                }
                let params: Vec<Option<Ty>> =
                    params.iter().map(|t| self.resolve_type(t, diags)).collect();
                let result = self.resolve_type(result, diags);
                // Declared only if every type is known (errors already reported).
                if let (Some(params), Some(result)) = (params.into_iter().collect(), result) {
                    self.externs
                        .insert(name.text.clone(), Extern { params, result });
                }
            }
            DeclKind::Param { .. }
            | DeclKind::Let { .. }
            | DeclKind::Check { .. }
            | DeclKind::Component { .. }
            | DeclKind::Plan { .. } => {}
        }
    }

    fn declare_unit(&mut self, name: &Name, definition: &UnitDef, diags: &mut Vec<Diagnostic>) {
        if self.units.contains_key(&name.text) {
            duplicate(name, diags);
            return;
        }
        let unit = match definition {
            // `unit m : Length`: the base unit of a base dimension, scale 1.
            UnitDef::Base(dim) => {
                let Some(d) = self.dimensions.get(&dim.text).cloned() else {
                    let message = format!("unknown dimension `{}`", dim.text);
                    error(diags, "E0103", message, dim.span.clone());
                    return;
                };
                if d != Dimension::base(&dim.text) {
                    let message = format!(
                        "`{}` is a derived dimension; a base unit needs a base dimension",
                        dim.text
                    );
                    error(diags, "E0109", message, dim.span.clone());
                    return;
                }
                if !self.has_base_unit.insert(dim.text.clone()) {
                    let message = format!("`{}` already has a base unit", dim.text);
                    error(diags, "E0109", message, name.span.clone());
                    return;
                }
                Unit {
                    dimension: d,
                    scale: 1.0,
                }
            }
            // `unit mm = 0.001 m`: the dimension and SI value of the quantity.
            UnitDef::Scaled(q) => {
                let Some((dimension, scale)) = self.quantity(q, diags) else {
                    return;
                };
                if scale <= 0.0 {
                    let message = "a unit must have a positive scale".to_string();
                    error(diags, "E0109", message, q.span.clone());
                    return;
                }
                Unit { dimension, scale }
            }
        };
        self.units.insert(name.text.clone(), unit);
    }

    /// A named product `kind Torque = Force * LeverArm` (section 2.9,
    /// decision K6): an alias for its kind expression. E0110 if the product
    /// has no kind in it, is a single kind, or already has a name.
    fn declare_named(&mut self, name: &Name, p: &Product, diags: &mut Vec<Diagnostic>) {
        let Some(k) = self.product_kind(p, diags) else {
            return;
        };
        let problem = if k.is_plain() {
            Some(format!(
                "`{}` has no kind in it, only the dimension `{}`; declare it with \
                 `dimension {} = ...` instead",
                name.text,
                k.residual(),
                name.text
            ))
        } else if let Some(single) = k.single() {
            Some(format!(
                "`{}` would only be another name for the kind `{single}`",
                name.text
            ))
        } else {
            self.name_of(&k).map(|other| {
                format!(
                    "`{}` and `{other}` would name the same product `{k}`",
                    name.text
                )
            })
        };
        match problem {
            Some(message) => error(diags, "E0110", message, p.span.clone()),
            None => {
                self.named.insert(name.text.clone(), k);
            }
        }
    }

    /// The name of a named product equal to `k`, if there is one.
    fn name_of(&self, k: &KindExpr) -> Option<&str> {
        self.named
            .iter()
            .find(|(_, named)| *named == k)
            .map(|(n, _)| n.as_str())
    }

    /// `τ`, displayed with its name if it equals a named product (K6).
    pub fn with_name(&self, ty: Ty) -> Ty {
        match ty {
            Ty::Kind(k) => {
                let name = self.name_of(&k).map(str::to_string);
                Ty::Kind(k.named(name))
            }
            other => other,
        }
    }

    /// Dimensions, kinds and geometry types share one namespace.
    fn is_new_type_name(&self, name: &Name, diags: &mut Vec<Diagnostic>) -> bool {
        let taken = self.dimensions.contains_key(&name.text)
            || self.kinds.contains_key(&name.text)
            || self.named.contains_key(&name.text)
            || GEOMETRY.contains(&name.text.as_str());
        if taken {
            duplicate(name, diags);
        }
        !taken
    }

    /// The parent of a kind (section 2.4): another kind, or the plain
    /// quantity of a dimension.
    fn kind_parent(&self, parent: &Product, diags: &mut Vec<Diagnostic>) -> Option<Ty> {
        match &parent.kind {
            ProductKind::Atom { name, power: 1 } if self.kinds.contains_key(&name.text) => {
                Some(Ty::kind(&name.text))
            }
            ProductKind::Atom { name, power: 1 } if self.named.contains_key(&name.text) => {
                let message = format!(
                    "a kind cannot be declared below the named product `{}` yet",
                    name.text
                );
                error(diags, "E0110", message, name.span.clone());
                None
            }
            _ => self.product_dimension(parent, diags).map(Ty::Quantity),
        }
    }

    /// The meaning `⟦T⟧` of a type written in the source (section 3.2).
    pub fn resolve_type(&self, ty: &Type, diags: &mut Vec<Diagnostic>) -> Option<Ty> {
        match &ty.kind {
            TypeKind::Product(p) => match &p.kind {
                ProductKind::Atom { name, power: 1 } if GEOMETRY.contains(&name.text.as_str()) => {
                    Some(Ty::Geometry(name.text.clone()))
                }
                // Decision K4: kinds in a product type are kept as factors.
                _ => self
                    .product_kind(p, diags)
                    .map(|k| self.with_name(Ty::norm(k))),
            },
            // `Tol<T, q>` means `⟦T⟧`; Feature 1 only checks the dimension of q.
            TypeKind::Tol { inner, tolerance } => {
                let inner_ty = self.resolve_type(inner, diags)?;
                let (tol_dim, _) = self.quantity(tolerance, diags)?;
                match self.dim(&inner_ty) {
                    Some(d) if d == tol_dim => {}
                    Some(d) => {
                        let message = format!(
                            "dimension mismatch: the tolerance is `{tol_dim}`, but the value is `{d}`"
                        );
                        error(diags, "E0101", message, tolerance.span.clone());
                    }
                    None => {
                        let message = format!(
                            "`{inner_ty}` is not a quantity, so it cannot have a tolerance"
                        );
                        error(diags, "E0105", message, inner.span.clone());
                    }
                }
                Some(inner_ty)
            }
        }
    }

    /// The kind expression of a product of dimensions, kinds and named
    /// products (section 2.9): `Force * LeverArm`, `BayWidth^2 * FloorHeight`.
    pub fn product_kind(&self, p: &Product, diags: &mut Vec<Diagnostic>) -> Option<KindExpr> {
        match &p.kind {
            ProductKind::Atom { name, power } => {
                let k = if let Some(d) = self.dimensions.get(&name.text) {
                    KindExpr::plain(d.clone())
                } else if self.kinds.contains_key(&name.text) {
                    KindExpr::kind(&name.text)
                } else if let Some(k) = self.named.get(&name.text) {
                    k.clone()
                } else {
                    let message = format!("unknown dimension or kind `{}`", name.text);
                    error(diags, "E0103", message, name.span.clone());
                    return None;
                };
                Some(k.pow(*power))
            }
            ProductKind::Mul(a, b) => {
                // Both sides first, so errors in both are reported.
                let a = self.product_kind(a, diags);
                let b = self.product_kind(b, diags);
                Some(a?.mul(&b?))
            }
            ProductKind::Div(a, b) => {
                let a = self.product_kind(a, diags);
                let b = self.product_kind(b, diags);
                Some(a?.div(&b?))
            }
        }
    }

    /// The meaning `⟦p⟧` of a dimension expression (section 2.2): the
    /// dimension of its kind expression, so a kind contributes its dimension.
    pub fn product_dimension(&self, p: &Product, diags: &mut Vec<Diagnostic>) -> Option<Dimension> {
        let k = self.product_kind(p, diags)?;
        self.dim(&Ty::norm(k))
    }

    /// The meaning of a unit expression (section 2.3): dimensions combine as
    /// in `⟦p⟧`, and scales multiply as numbers.
    pub fn unit(&self, p: &Product, diags: &mut Vec<Diagnostic>) -> Option<Unit> {
        match &p.kind {
            ProductKind::Atom { name, power } => match self.units.get(&name.text) {
                Some(u) => Some(Unit {
                    dimension: u.dimension.pow(*power),
                    scale: u.scale.powi(*power),
                }),
                None => {
                    let message = format!("unknown unit `{}`", name.text);
                    error(diags, "E0104", message, name.span.clone());
                    None
                }
            },
            ProductKind::Mul(a, b) => {
                let a = self.unit(a, diags);
                let b = self.unit(b, diags);
                let (a, b) = (a?, b?);
                Some(Unit {
                    dimension: &a.dimension * &b.dimension,
                    scale: a.scale * b.scale,
                })
            }
            ProductKind::Div(a, b) => {
                let a = self.unit(a, diags);
                let b = self.unit(b, diags);
                let (a, b) = (a?, b?);
                Some(Unit {
                    dimension: &a.dimension / &b.dimension,
                    scale: a.scale / b.scale,
                })
            }
        }
    }

    /// A literal `v u` normalised to SI (section 2.3): its dimension and its
    /// SI value `v · s`. A literal without a unit is dimensionless.
    pub fn quantity(&self, q: &Quantity, diags: &mut Vec<Diagnostic>) -> Option<(Dimension, f64)> {
        match &q.unit {
            None => Some((Dimension::one(), q.value)),
            Some(p) => self
                .unit(p, diags)
                .map(|u| (u.dimension, q.value * u.scale)),
        }
    }

    /// `dim(τ)` (sections 2.5 and 2.9). `None` for geometry.
    pub fn dim(&self, ty: &Ty) -> Option<Dimension> {
        match ty {
            Ty::Quantity(d) => Some(d.clone()),
            Ty::Kind(k) => k.dim(|name| self.kind_dim(name)),
            Ty::Geometry(_) => None,
        }
    }

    /// The dimension of a declared kind: the dimension at the root of its tree.
    fn kind_dim(&self, name: &str) -> Option<Dimension> {
        match self.kinds.get(name)? {
            Ty::Quantity(d) => Some(d.clone()),
            parent => self.dim(parent),
        }
    }

    /// `parent(k)` (section 2.6). Only single declared kinds have a parent.
    pub fn parent(&self, ty: &Ty) -> Option<Ty> {
        match ty {
            Ty::Kind(k) => self.kinds.get(k.single()?).cloned(),
            _ => None,
        }
    }

    /// `K <: K'` for two declared kinds: go up from K by S-Kind, one parent at
    /// a time, until K' is found (S-Refl, S-Trans) or the root is reached.
    fn kind_below(&self, sub: &str, sup: &str) -> bool {
        let mut current = Some(sub);
        while let Some(k) = current {
            if k == sup {
                return true;
            }
            current = match self.kinds.get(k) {
                Some(Ty::Kind(parent)) => parent.single(),
                _ => None,
            };
        }
        false
    }

    /// How many parents a declared kind has above it.
    fn depth(&self, name: &str) -> usize {
        match self.kinds.get(name) {
            Some(Ty::Kind(parent)) => 1 + parent.single().map_or(0, |p| self.depth(p)),
            _ => 0,
        }
    }

    /// Subtyping `τ₁ <: τ₂` (sections 2.6 and 2.9, decision K7).
    ///
    /// 1. Equal types are subtypes of each other.
    /// 2. Every quantity type is a subtype of its root `Q(dim τ)`.
    /// 3. Monotone in positive factors: each positive kind factor of τ₂ must
    ///    be matched by a factor of τ₁ below it in the kind tree. Unmatched
    ///    factors of τ₁ are lifted to their root (their dimension).
    /// 4. Negative factors must be equal: contravariance is an open question.
    ///
    /// For single kinds this is exactly S-Refl, S-Kind and S-Trans.
    pub fn is_subtype(&self, sub: &Ty, sup: &Ty) -> bool {
        match (sub, sup) {
            (Ty::Geometry(a), Ty::Geometry(b)) => a == b,
            (Ty::Geometry(_), _) | (_, Ty::Geometry(_)) => false,
            (_, Ty::Quantity(d)) => self.dim(sub).as_ref() == Some(d),
            (Ty::Quantity(_), Ty::Kind(_)) => false,
            (Ty::Kind(a), Ty::Kind(b)) => {
                self.dim(sub) == self.dim(sup) && self.factors_below(a, b)
            }
        }
    }

    /// Rules 3 and 4 of `is_subtype`.
    fn factors_below(&self, a: &KindExpr, b: &KindExpr) -> bool {
        let negative = |k: &KindExpr| -> BTreeMap<String, i32> {
            k.kinds()
                .iter()
                .filter(|(_, e)| **e < 0)
                .map(|(n, e)| (n.clone(), *e))
                .collect()
        };
        if negative(a) != negative(b) {
            return false;
        }
        // One entry per copy: `Thickness^2` gives two.
        let mut copies: Vec<&str> = a
            .kinds()
            .iter()
            .filter(|(_, e)| **e > 0)
            .flat_map(|(n, e)| std::iter::repeat_n(n.as_str(), *e as usize))
            .collect();
        let mut targets: Vec<(&str, i32)> = b
            .kinds()
            .iter()
            .filter(|(_, e)| **e > 0)
            .map(|(n, e)| (n.as_str(), *e))
            .collect();
        // Deepest targets first. Kinds form a forest, so any copy that fits
        // a deep target also fits every shallower target on the same branch:
        // taking any fitting copy is never a wrong choice.
        targets.sort_by_key(|(n, _)| std::cmp::Reverse(self.depth(n)));
        for (target, count) in targets {
            for _ in 0..count {
                match copies.iter().position(|c| self.kind_below(c, target)) {
                    Some(i) => {
                        copies.swap_remove(i);
                    }
                    None => return false,
                }
            }
        }
        true
    }

    /// The join `τ₁ ⊔ τ₂` (sections 2.6 and 2.9). Both must have the same
    /// dimension. If one is a subtype of the other, the larger one. For two
    /// single kinds, their nearest common ancestor in the tree. Otherwise
    /// the root `Q(d)`, which is above both.
    pub fn join(&self, a: &Ty, b: &Ty) -> Ty {
        if self.is_subtype(a, b) {
            return b.clone();
        }
        if self.is_subtype(b, a) {
            return a.clone();
        }
        let mut current = a.clone();
        while let Some(parent) = self.parent(&current) {
            if self.is_subtype(b, &parent) {
                return parent;
            }
            current = parent;
        }
        match self.dim(a) {
            Some(d) => Ty::Quantity(d),
            None => a.clone(),
        }
    }

    /// A unit to show values of dimension `d` in messages, and its scale:
    /// `preferred` if it is a unit of `d` (the unit written in the rule),
    /// else `mm` for lengths (the convention in building design), else a
    /// unit of scale 1 (`m`, `N`, `Pa`), else none.
    pub fn display_unit(&self, d: &Dimension, preferred: Option<&str>) -> Option<(String, f64)> {
        let of_d = |name: &str| {
            self.units
                .get(name)
                .filter(|u| u.dimension == *d)
                .map(|u| (name.to_string(), u.scale))
        };
        if let Some(u) = preferred.and_then(of_d) {
            return Some(u);
        }
        if let Some(u) = of_d("mm") {
            return Some(u);
        }
        let mut si: Vec<&String> = self
            .units
            .iter()
            .filter(|(_, u)| u.dimension == *d && u.scale == 1.0)
            .map(|(n, _)| n)
            .collect();
        si.sort();
        si.first().and_then(|n| of_d(n))
    }

    /// The chain of a type up the kind tree, for messages: `GlassThickness`,
    /// `Thickness`, `Length`. A kind expression is followed by its
    /// dimension, and a dimension is shown alone.
    pub fn chain(&self, ty: &Ty) -> Vec<String> {
        let mut chain = vec![ty.to_string()];
        let mut current = ty.clone();
        while let Some(parent) = self.parent(&current) {
            chain.push(parent.to_string());
            current = parent;
        }
        if let (Ty::Kind(_), Some(d)) = (&current, self.dim(&current)) {
            chain.push(d.to_string());
        }
        chain
    }

    /// Every declared kind and its parent, as text, sorted by name: the
    /// kind tree, for tools such as the playground.
    pub fn kind_tree(&self) -> Vec<(String, String)> {
        let mut tree: Vec<(String, String)> = self
            .kinds
            .iter()
            .map(|(k, parent)| (k.clone(), parent.to_string()))
            .collect();
        tree.sort();
        tree
    }

    /// The type of an `extern` function, if it is declared.
    pub fn extern_fn(&self, name: &str) -> Option<&Extern> {
        self.externs.get(name)
    }
}

pub(crate) fn error(diags: &mut Vec<Diagnostic>, code: &'static str, message: String, span: Span) {
    diags.push(Diagnostic {
        code,
        message,
        span,
        ..Default::default()
    });
}

fn duplicate(name: &Name, diags: &mut Vec<Diagnostic>) {
    let message = format!("`{}` is already declared", name.text);
    error(diags, "E0107", message, name.span.clone());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Declare everything in `source`; return Σ and the error codes.
    fn declare_all(source: &str) -> (Signature, Vec<&'static str>) {
        let (program, parse_errors) = syntax::parser::parse(source);
        assert_eq!(parse_errors, vec![], "test source must parse");
        let mut sig = Signature::default();
        let mut diags = Vec::new();
        for decl in &program.decls {
            sig.declare(decl, &mut diags);
        }
        (sig, diags.iter().map(|d| d.code).collect())
    }

    fn length() -> Ty {
        Ty::Quantity(Dimension::base("Length"))
    }

    fn kind(name: &str) -> Ty {
        Ty::kind(name)
    }

    /// The kind forest of section 2.4.
    const KINDS: &str = "
        dimension Length
        kind Thickness      : Length
        kind Inset          : Length
        kind GlassThickness : Thickness
    ";

    // Dimensions (section 2.2)

    #[test]
    fn prelude_has_no_errors() {
        let (_, codes) = declare_all(crate::PRELUDE);
        assert_eq!(codes, Vec::<&str>::new());
    }

    #[test]
    fn derived_dimensions_are_computed() {
        let (sig, _) = declare_all(crate::PRELUDE);
        assert_eq!(
            sig.dimensions["Force"].to_string(),
            "Length * Mass * Time^-2"
        );
        assert_eq!(
            sig.dimensions["Pressure"].to_string(),
            "Length^-1 * Mass * Time^-2"
        );
    }

    #[test]
    fn unknown_dimension_is_e0103() {
        let (_, codes) = declare_all("dimension Area = Length^2");
        assert_eq!(codes, vec!["E0103"]);
    }

    #[test]
    fn duplicate_type_name_is_e0107() {
        let (_, codes) = declare_all("dimension Length\ndimension Length\nkind Length : Length");
        assert_eq!(codes, vec!["E0107", "E0107"]);
    }

    // Units (section 2.3)

    #[test]
    fn units_are_normalised_to_si() {
        let (sig, _) = declare_all(crate::PRELUDE);
        assert_eq!(sig.units["mm"].scale, 0.001);
        assert_eq!(sig.units["kN"].scale, 1000.0);
        assert_eq!(sig.units["MPa"].scale, 1e6);
        assert_eq!(sig.units["N"].dimension, sig.dimensions["Force"]);
    }

    #[test]
    fn unknown_unit_is_e0104() {
        let (_, codes) = declare_all("dimension Length\nunit mm = 0.001 m");
        assert_eq!(codes, vec!["E0104"]);
    }

    #[test]
    fn base_unit_of_derived_dimension_is_e0109() {
        let (_, codes) =
            declare_all("dimension Length\ndimension Area = Length^2\nunit sqm : Area");
        assert_eq!(codes, vec!["E0109"]);
    }

    #[test]
    fn second_base_unit_is_e0109() {
        let (_, codes) = declare_all("dimension Length\nunit m : Length\nunit metre : Length");
        assert_eq!(codes, vec!["E0109"]);
    }

    // Kinds and subtyping (sections 2.4 and 2.6)

    #[test]
    fn kind_has_dimension_of_its_parent() {
        let (sig, codes) = declare_all(KINDS);
        assert_eq!(codes, Vec::<&str>::new());
        assert_eq!(sig.dim(&kind("GlassThickness")), sig.dim(&length()));
    }

    #[test]
    fn subtyping_table_of_section_2_6() {
        let (sig, _) = declare_all(KINDS);
        let area = Ty::Quantity(Dimension::base("Length").pow(2));
        let curve = Ty::Geometry("Curve".to_string());
        let surface = Ty::Geometry("Surface".to_string());

        assert!(sig.is_subtype(&kind("Thickness"), &length()));
        assert!(sig.is_subtype(&kind("GlassThickness"), &length()));
        assert!(sig.is_subtype(&kind("GlassThickness"), &kind("Thickness")));
        assert!(!sig.is_subtype(&length(), &kind("Thickness")));
        assert!(!sig.is_subtype(&kind("Inset"), &kind("Thickness"))); // the Fig. 5 swap
        assert!(!sig.is_subtype(&length(), &area));
        assert!(!sig.is_subtype(&curve, &surface));
    }

    // Kind expressions (section 2.9, decision K7)

    fn expr(factors: &[(&str, i32)], residual: Dimension) -> Ty {
        let k = factors.iter().fold(KindExpr::plain(residual), |k, (n, e)| {
            k.mul(&KindExpr::kind(n).pow(*e))
        });
        Ty::norm(k)
    }

    #[test]
    fn subtyping_of_kind_expressions() {
        let (sig, _) = declare_all(KINDS);
        let one = Dimension::one;
        let l = || Dimension::base("Length");
        let glass_sq = expr(&[("GlassThickness", 2)], one());
        let glass_t = expr(&[("GlassThickness", 1), ("Thickness", 1)], one());
        let thick_sq = expr(&[("Thickness", 2)], one());
        let thick_len = expr(&[("Thickness", 1)], l());
        // Rule 3: each positive factor may go up its own branch.
        assert!(sig.is_subtype(&glass_sq, &thick_sq));
        assert!(sig.is_subtype(&glass_sq, &glass_t));
        assert!(sig.is_subtype(&glass_t, &thick_sq));
        assert!(!sig.is_subtype(&thick_sq, &glass_sq));
        // An unmatched factor is lifted to its root.
        assert!(sig.is_subtype(&glass_sq, &thick_len));
        assert!(!sig.is_subtype(&thick_len, &thick_sq));
        // Rule 2: everything is below its root.
        assert!(sig.is_subtype(&glass_sq, &Ty::Quantity(l().pow(2))));
        // Different branches stay apart.
        let inset_t = expr(&[("Inset", 1), ("Thickness", 1)], one());
        assert!(!sig.is_subtype(&inset_t, &thick_sq));
        // Rule 4: negative factors must be equal (no contravariance yet).
        let per_glass = expr(&[("GlassThickness", -1)], l().pow(2));
        let per_thick = expr(&[("Thickness", -1)], l().pow(2));
        assert!(!sig.is_subtype(&per_glass, &per_thick));
        assert!(!sig.is_subtype(&per_thick, &per_glass));
        assert!(sig.is_subtype(&per_glass, &per_glass));
    }

    #[test]
    fn join_of_kind_expressions() {
        let (sig, _) = declare_all(KINDS);
        let one = Dimension::one;
        let glass_sq = expr(&[("GlassThickness", 2)], one());
        let thick_sq = expr(&[("Thickness", 2)], one());
        let inset_sq = expr(&[("Inset", 2)], one());
        let area = Ty::Quantity(Dimension::base("Length").pow(2));
        assert_eq!(sig.join(&glass_sq, &thick_sq), thick_sq);
        assert_eq!(sig.join(&inset_sq, &thick_sq), area);
    }

    #[test]
    fn join_is_nearest_common_ancestor() {
        let (sig, _) = declare_all(KINDS);
        assert_eq!(sig.join(&kind("Thickness"), &kind("Inset")), length());
        assert_eq!(
            sig.join(&kind("GlassThickness"), &kind("Thickness")),
            kind("Thickness")
        );
        assert_eq!(
            sig.join(&kind("Thickness"), &kind("GlassThickness")),
            kind("Thickness")
        );
    }

    // Types written in the source (section 3.2)

    #[test]
    fn extern_types_are_resolved() {
        let (sig, _) = declare_all(crate::PRELUDE);
        let thicken = Extern {
            params: vec![Ty::Geometry("Surface".to_string()), kind("Thickness")],
            result: Ty::Geometry("Solid".to_string()),
        };
        assert_eq!(sig.externs["thicken"], thicken);
        assert_eq!(
            sig.externs["area"].result,
            Ty::Quantity(Dimension::base("Length").pow(2))
        );
    }

    #[test]
    fn tolerance_must_have_the_value_dimension() {
        let source = "
            dimension Length
            dimension Time
            unit m : Length
            unit s : Time
            unit mm = 0.001 m
            extern f(Tol<Length, 2.5 mm>) -> Length
            extern g(Tol<Length, 2 s>) -> Length
        ";
        let (sig, codes) = declare_all(source);
        assert_eq!(codes, vec!["E0101"]);
        assert_eq!(sig.externs["f"].params, vec![length()]);
    }
}
