//! The type checker (`docs/feature-1-dimensions.md`, section 3). One method
//! per typing rule; the rule names are in the comments.
//!
//! Besides its type, each expression also gets its SI value when it is known
//! without running geometry (constant folding): a nominal value and an
//! interval, for tolerances (Feature 2). The playground uses these values to
//! draw the panel, and design rules (`where`, `check`) are decided on them.

use diagnostics::{Diagnostic, Span};
use syntax::ast::{
    BinOp, Comparison, Decl, DeclKind, Expr, ExprKind, Name, Predicate, Program, Step,
};

use crate::dimension::Dimension;
use crate::kind_expr::KindExpr;
use crate::rules::{self, Outcome};
use crate::signature::{Signature, error};
use crate::types::Ty;
use crate::value::Value;

/// One entry of Γ: a declared value, its type, and its SI value if known.
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub name: String,
    pub ty: Ty,
    pub value: Option<Value>,
}

/// The result of checking a program.
#[derive(Debug)]
pub struct Analysis {
    pub diagnostics: Vec<Diagnostic>,
    /// The final environment Γ, in declaration order.
    pub bindings: Vec<Binding>,
}

/// The type of an expression, and its SI value if known.
type Typed = (Ty, Option<Value>);

/// Check a parsed program, starting from the signature `sig` (the prelude).
/// `source` is the program's text, quoted in the messages of design rules.
pub fn check_program(sig: Signature, program: &Program, source: &str) -> Analysis {
    let mut checker = Checker {
        sig,
        env: Vec::new(),
        diags: Vec::new(),
        source,
        components: Vec::new(),
    };
    for decl in &program.decls {
        checker.declaration(decl);
    }
    Analysis {
        diagnostics: checker.diags,
        bindings: checker.env,
    }
}

struct Checker<'s> {
    /// Σ: grows when the program declares its own kinds, units or externs.
    sig: Signature,
    /// Γ: the values declared so far (section 3.1).
    env: Vec<Binding>,
    diags: Vec<Diagnostic>,
    source: &'s str,
    /// The components declared so far (Feature 3, preview).
    components: Vec<String>,
}

impl Checker<'_> {
    // Declarations (section 3.5)

    fn declaration(&mut self, decl: &Decl) {
        match &decl.kind {
            // D-Param
            DeclKind::Param {
                name,
                ty,
                default,
                refinement,
            } => {
                let Some(sigma) = self.sig.resolve_type(ty, &mut self.diags) else {
                    return;
                };
                let v = match default {
                    Some(e) => self.annotated(e, &sigma),
                    None => None,
                };
                self.bind(name, sigma, v);
                // Checked with x in scope: `where thickness > 0 m`.
                if let Some(p) = refinement {
                    self.predicate(p, Rule::Where);
                }
            }
            // D-Let
            DeclKind::Let {
                name,
                ty: Some(ty),
                value,
            } => {
                let Some(sigma) = self.sig.resolve_type(ty, &mut self.diags) else {
                    return;
                };
                let v = self.annotated(value, &sigma);
                self.bind(name, sigma, v);
            }
            // D-Infer: x gets the type of its value.
            DeclKind::Let {
                name,
                ty: None,
                value,
            } => {
                if let Some((tau, v)) = self.expr(value) {
                    self.bind(name, tau, v);
                }
            }
            // A design rule on several values (Feature 2).
            DeclKind::Check { predicate } => self.predicate(predicate, Rule::Check),
            // Feature 3 (preview): only the order of installation (K10).
            DeclKind::Component { name, .. } => {
                if self.components.contains(&name.text) {
                    let message = format!("`{}` is already declared", name.text);
                    self.report("E0107", message, name.span.clone());
                } else {
                    self.components.push(name.text.clone());
                }
            }
            DeclKind::Plan { steps, .. } => self.plan(steps),
            // Declarations of concepts go to Σ.
            DeclKind::Dimension { .. }
            | DeclKind::Unit { .. }
            | DeclKind::Kind { .. }
            | DeclKind::Extern { .. } => self.sig.declare(decl, &mut self.diags),
        }
    }

    /// The order of a construction plan (decision K10, preview): in
    /// `install A on B`, B must have been installed by an earlier step of the
    /// same plan (E0301). Every component must be declared (E0103).
    fn plan(&mut self, steps: &[Step]) {
        let mut installed: Vec<&str> = Vec::new();
        for step in steps {
            for name in std::iter::once(&step.component).chain(&step.on) {
                if !self.components.contains(&name.text) {
                    let message = format!("unknown component `{}`", name.text);
                    self.report("E0103", message, name.span.clone());
                }
            }
            if let Some(on) = &step.on
                && self.components.contains(&on.text)
                && !installed.contains(&on.text.as_str())
            {
                let message = format!(
                    "`{}` is installed on `{}`, but `{}` is not installed yet",
                    step.component.text, on.text, on.text
                );
                self.report("E0301", message, step.span.clone());
            }
            installed.push(&step.component.text);
        }
    }

    /// `Γ ⊢ e : τ` and `τ ◁ σ`, for a declaration with a type annotation.
    fn annotated(&mut self, e: &Expr, sigma: &Ty) -> Option<Value> {
        let (tau, v) = self.expr(e)?;
        if !self.is_assignable(&tau, sigma) {
            self.mismatch(&tau, sigma, e.span.clone());
        }
        v
    }

    /// Assignability `τ ◁ σ` (section 2.7).
    fn is_assignable(&self, tau: &Ty, sigma: &Ty) -> bool {
        match tau {
            // A-Kind: a plain quantity of the right dimension receives the kind.
            Ty::Quantity(d) if self.sig.dim(sigma).as_ref() == Some(d) => true,
            // A-Sub
            _ => self.sig.is_subtype(tau, sigma),
        }
    }

    /// `Γ, x : τ`, after checking `x ∉ Γ` (E0107).
    fn bind(&mut self, name: &Name, ty: Ty, value: Option<Value>) {
        if self.lookup(&name.text).is_some() {
            let message = format!("`{}` is already declared", name.text);
            self.report("E0107", message, name.span.clone());
            return;
        }
        self.env.push(Binding {
            name: name.text.clone(),
            ty,
            value,
        });
    }

    /// `x : τ ∈ Γ`
    fn lookup(&self, name: &str) -> Option<&Binding> {
        self.env.iter().find(|b| b.name == name)
    }

    /// T-Cmp for every comparison of a `where` or `check` (section 3.4),
    /// then the design rule itself, when its values are known (K8, K9).
    fn predicate(&mut self, p: &Predicate, rule: Rule) {
        for c in &p.comparisons {
            let lhs = self.quantity_expr(&c.lhs);
            let rhs = self.quantity_expr(&c.rhs);
            if let (Some((l, lv)), Some((r, rv))) = (lhs, rhs)
                && self.same_dimension(&l, &r, c.span.clone()).is_some()
            {
                self.unrelated_kinds(&l, &r, "compared", c.span.clone());
                // An unknown value (a `param` without a default, a call):
                // the rule cannot be decided here, which is not an error.
                if let (Some(lv), Some(rv)) = (lv, rv) {
                    self.decide(c, rule, lv, rv, &self.dim(&l));
                }
            }
        }
    }

    /// Decide one comparison of a design rule (K8, K9):
    ///
    /// | Outcome | `where`, exact values | `where` with a tolerance, `check` |
    /// |---------|-----------------------|-----------------------------------|
    /// | true for every value | ok | ok |
    /// | true at nominal only | — | W0201, with the worst case |
    /// | false at nominal | E0201 | E0202 |
    fn decide(&mut self, c: &Comparison, rule: Rule, l: Value, r: Value, d: &Dimension) {
        let unit = self.rule_unit(c, d);
        let show = |v: f64| show_value(v, d, unit.as_ref());
        let text = &self.source[c.span.clone()];
        let op = rules::symbol(c.op);
        match rules::decide(c.op, l, r) {
            Outcome::Holds => {}
            Outcome::WorstCase(wl, wr) => {
                let message = format!(
                    "`{text}` holds at nominal ({} {op} {}), but not in the worst case \
                     ({} {} {})",
                    show(l.nominal),
                    show(r.nominal),
                    show(wl),
                    rules::negate(c.op),
                    show(wr),
                );
                self.report("W0201", message, c.span.clone());
            }
            Outcome::Fails { everywhere } => {
                let exact = l.is_exact() && r.is_exact();
                let (code, label) = match rule {
                    Rule::Where if exact => ("E0201", "design rule"),
                    Rule::Where => ("E0202", "design rule"),
                    Rule::Check => ("E0202", "check"),
                };
                let mut sides = Vec::new();
                for (e, v) in [(&c.lhs, l), (&c.rhs, r)] {
                    if !matches!(e.kind, ExprKind::Quantity(_)) {
                        let side = &self.source[e.span.clone()];
                        sides.push(format!("`{side}` = {}", show(v.nominal)));
                    }
                }
                let at = match (exact, everywhere) {
                    (true, _) => "",
                    (false, true) => " for every value within the tolerances",
                    (false, false) => " at nominal",
                };
                let message = if sides.is_empty() {
                    format!("the {label} `{text}` is false{at}")
                } else {
                    let verb = if sides.len() == 1 { "breaks" } else { "break" };
                    format!("{} {verb} the {label} `{text}`{at}", sides.join(" and "))
                };
                self.report(code, message, c.span.clone());
            }
        }
    }

    /// The unit to show a rule's values in: the first unit of dimension `d`
    /// written in the rule (`60 mm` in `pane < 60 mm`), else a default.
    fn rule_unit(&self, c: &Comparison, d: &Dimension) -> Option<(String, f64)> {
        let written = written_unit(&c.lhs).or_else(|| written_unit(&c.rhs));
        let name = written.map(|span| &self.source[span]);
        self.sig.display_unit(d, name)
    }

    // Expressions (section 3.3)

    /// `Γ ⊢ e : τ`. `None` means an error was reported.
    fn expr(&mut self, e: &Expr) -> Option<Typed> {
        match &e.kind {
            // T-Lit and T-Num: the value is normalised to SI.
            ExprKind::Quantity(q) => {
                let (d, v) = self.sig.quantity(q, &mut self.diags)?;
                Some((Ty::Quantity(d), Some(Value::exact(v))))
            }
            // T-Var
            ExprKind::Name(name) => {
                let found = self.lookup(&name.text).map(|b| (b.ty.clone(), b.value));
                if found.is_none() {
                    let message = format!("unknown name `{}`", name.text);
                    self.report("E0103", message, name.span.clone());
                }
                found
            }
            // T-Neg
            ExprKind::Neg(inner) => {
                let (ty, v) = self.quantity_expr(inner)?;
                Some((ty, v.map(Value::negate)))
            }
            ExprKind::Binary { op, lhs, rhs } => {
                // Both sides first, so errors in both are reported.
                let l = self.quantity_expr(lhs);
                let r = self.quantity_expr(rhs);
                let ((lt, lv), (rt, rv)) = (l?, r?);
                match op {
                    BinOp::Add => Some((
                        self.add(&lt, &rt, e.span.clone())?,
                        both(lv, rv, Value::plus),
                    )),
                    BinOp::Sub => Some((
                        self.add(&lt, &rt, e.span.clone())?,
                        both(lv, rv, Value::minus),
                    )),
                    BinOp::Mul => Some((self.mul(&lt, &rt), both(lv, rv, Value::times))),
                    BinOp::Div => Some((self.div(&lt, &rt), both(lv, rv, Value::over))),
                }
            }
            // T-Pow: raise the kind expression (decision K4).
            ExprKind::Power { base, power } => {
                let (ty, v) = self.quantity_expr(base)?;
                let k = kind_expr(&ty).pow(*power);
                let v = v.and_then(|v| v.powi(*power));
                Some((self.sig.with_name(Ty::norm(k)), v))
            }
            // T-Tol: the tolerance has the dimension of the value. The value
            // is the interval `[v - t, v + t]` (Feature 2).
            ExprKind::Tolerance { value, tolerance } => {
                let v = self.quantity_expr(value);
                let t = self.quantity_expr(tolerance);
                let ((vt, vv), (tt, tv)) = (v?, t?);
                self.same_dimension(&vt, &tt, tolerance.span.clone())?;
                // The largest size of the tolerance, if it is itself an interval.
                let t = tv.map(|t| t.lo.abs().max(t.hi.abs()));
                Some((
                    vt,
                    both(vv, t.map(Value::exact), |v, t| v.tolerance(t.nominal)),
                ))
            }
            ExprKind::Call { func, args } => self.call(func, args, e.span.clone()),
        }
    }

    /// `Γ ⊢ e : τ` where τ must be a quantity type (E0105 otherwise).
    fn quantity_expr(&mut self, e: &Expr) -> Option<Typed> {
        let (ty, v) = self.expr(e)?;
        if !ty.is_quantity() {
            let message = format!("`{ty}` is not a quantity, so it cannot be used in arithmetic");
            self.report("E0105", message, e.span.clone());
            return None;
        }
        Some((ty, v))
    }

    /// T-Add (also for `-`): equal dimensions, result `τ₁ ⊕ τ₂` (section 2.8).
    fn add(&mut self, a: &Ty, b: &Ty, span: Span) -> Option<Ty> {
        self.same_dimension(a, b, span.clone())?;
        Some(match (a, b) {
            // A plain side takes the other side's kind.
            (Ty::Quantity(_), _) => b.clone(),
            (_, Ty::Quantity(_)) => a.clone(),
            // Two kinds: their join, with W0101 if it has no kind left.
            _ => {
                self.unrelated_kinds(a, b, "added", span);
                self.sig.join(a, b)
            }
        })
    }

    /// W0101 (section 2.8): two kinds whose join is a plain `Q(d)`, so they
    /// share no declared kind. `WallThickness + BeamSpan` warns;
    /// `BendingStress < YieldStress` does not, as both are below `Stress`.
    fn unrelated_kinds(&mut self, a: &Ty, b: &Ty, verb: &str, span: Span) {
        let (Ty::Kind(_), Ty::Kind(_)) = (a, b) else {
            return;
        };
        let join = self.sig.join(a, b);
        if let Ty::Quantity(d) = join {
            let message = format!(
                "`{a}` and `{b}` are {verb}, but they have no common kind, only the dimension `{d}`; \
                 declare a kind above both if this is intended"
            );
            let mut notes = vec![self.sig.chain(a).join(" → "), self.sig.chain(b).join(" → ")];
            notes.push(format!("The closest common type is the plain `{d}`."));
            self.diags.push(Diagnostic {
                code: "W0101",
                message,
                span,
                notes,
                types: None,
            });
        }
    }

    /// T-Scale, T-Scale' and T-Mul (decisions K3 and K4): kinds are kept
    /// as factors, `norm(k(τ₁) · k(τ₂))`.
    fn mul(&self, a: &Ty, b: &Ty) -> Ty {
        if is_number(b) {
            a.clone()
        } else if is_number(a) {
            b.clone()
        } else {
            self.sig
                .with_name(Ty::norm(kind_expr(a).mul(&kind_expr(b))))
        }
    }

    /// T-Scale and T-Div. Dividing *by* a number keeps the kind; otherwise
    /// `norm(k(τ₁) · k(τ₂)⁻¹)`, so `1 / thickness` is `Thickness^-1`.
    fn div(&self, a: &Ty, b: &Ty) -> Ty {
        if is_number(b) {
            a.clone()
        } else {
            self.sig
                .with_name(Ty::norm(kind_expr(a).div(&kind_expr(b))))
        }
    }

    /// T-Call: every argument must be a subtype of its parameter.
    fn call(&mut self, func: &Name, args: &[Expr], span: Span) -> Option<Typed> {
        let typed: Vec<Option<Typed>> = args.iter().map(|a| self.expr(a)).collect();
        let Some(f) = self.sig.extern_fn(&func.text).cloned() else {
            let message = format!("unknown function `{}`", func.text);
            self.report("E0103", message, func.span.clone());
            return None;
        };
        if f.params.len() != args.len() {
            let message = format!(
                "`{}` takes {} argument(s), but {} were given",
                func.text,
                f.params.len(),
                args.len()
            );
            self.report("E0106", message, span);
        } else {
            for ((arg, typed), param) in args.iter().zip(typed).zip(&f.params) {
                if let Some((tau, _)) = typed
                    && !self.sig.is_subtype(&tau, param)
                {
                    self.mismatch(&tau, param, arg.span.clone());
                }
            }
        }
        // The result type is known even if an argument is wrong, so one
        // mistake does not cause more errors in later lines.
        Some((f.result, None))
    }

    // Errors

    /// The premise `dim(τ₁) = dim(τ₂)` of T-Add, T-Tol and T-Cmp (E0101).
    fn same_dimension(&mut self, a: &Ty, b: &Ty, span: Span) -> Option<()> {
        if self.dim(a) == self.dim(b) {
            return Some(());
        }
        let message = format!(
            "dimension mismatch: {} and {} have different dimensions",
            self.describe(a),
            self.describe(b)
        );
        self.report("E0101", message, span);
        None
    }

    /// Report `τ` found where `σ` was expected (sections 3.3 and 3.5).
    fn mismatch(&mut self, found: &Ty, expected: &Ty, span: Span) {
        let (code, message) = match (self.sig.dim(found), self.sig.dim(expected)) {
            (Some(df), Some(de)) if df == de => {
                let detail = match found {
                    Ty::Quantity(_) => format!(
                        "a plain `{df}` has no kind; declare it first, e.g. `param x : {expected} = ...`"
                    ),
                    _ => format!("both are `{de}`, but they mean different things"),
                };
                let message =
                    format!("kind mismatch: expected `{expected}`, found `{found}` ({detail})");
                let notes = self.kind_notes(found, expected);
                self.diags.push(Diagnostic {
                    code: "E0102",
                    message,
                    span,
                    notes,
                    types: Some((expected.to_string(), found.to_string())),
                });
                return;
            }
            (Some(_), Some(_)) => {
                let message = format!(
                    "dimension mismatch: expected {}, found {}",
                    self.describe(expected),
                    self.describe(found)
                );
                ("E0101", message)
            }
            _ => {
                let message = format!("type mismatch: expected `{expected}`, found `{found}`");
                ("E0108", message)
            }
        };
        self.report(code, message, span);
    }

    /// The note of a kind mismatch (E0102) or of unrelated kinds (W0101):
    /// both chains up the kind tree, and why they do not fit.
    ///
    /// ```text
    /// Inset → Length
    /// Thickness → Length
    /// They are both `Length`, but neither is a kind of the other.
    /// ```
    fn kind_notes(&self, found: &Ty, expected: &Ty) -> Vec<String> {
        let (f, e) = (self.sig.chain(found), self.sig.chain(expected));
        let reason = if matches!(found, Ty::Quantity(_)) {
            format!("A plain `{found}` has no kind yet: it gets one where it is declared.")
        } else if self.sig.is_subtype(expected, found) {
            format!("Every `{expected}` is a `{found}`, but not every `{found}` is a `{expected}`.")
        } else {
            let common = self.sig.join(found, expected);
            match common {
                Ty::Quantity(d) => {
                    format!("They are both `{d}`, but neither is a kind of the other.")
                }
                k => format!("They meet at `{k}`, but neither is a kind of the other."),
            }
        };
        vec![f.join(" → "), e.join(" → "), reason]
    }

    /// `` `Thickness` (Length) `` for a kind, so messages also show the dimension.
    fn describe(&self, ty: &Ty) -> String {
        match ty {
            Ty::Kind(_) => format!("`{ty}` ({})", self.dim(ty)),
            _ => format!("`{ty}`"),
        }
    }

    /// `dim(τ)` for a quantity type.
    fn dim(&self, ty: &Ty) -> Dimension {
        self.sig
            .dim(ty)
            .expect("quantity types always have a dimension")
    }

    fn report(&mut self, code: &'static str, message: String, span: Span) {
        error(&mut self.diags, code, message, span);
    }
}

/// The value of `a ∘ b`, if both values are known and the result is finite.
/// The value of `a ∘ b`, if both values are known and the result is finite
/// (`None` for an overflow or a division by an interval around zero).
fn both(
    a: Option<Value>,
    b: Option<Value>,
    op: impl Fn(Value, Value) -> Option<Value>,
) -> Option<Value> {
    op(a?, b?)
}

/// Where a design rule comes from: its outcome codes differ (K8, K9).
#[derive(Clone, Copy)]
enum Rule {
    Where,
    Check,
}

/// The span of the first unit written in `e` (`mm` in `pane < 60 mm`).
fn written_unit(e: &Expr) -> Option<Span> {
    match &e.kind {
        ExprKind::Quantity(q) => q.unit.as_ref().map(|u| u.span.clone()),
        ExprKind::Neg(inner) | ExprKind::Power { base: inner, .. } => written_unit(inner),
        ExprKind::Binary { lhs, rhs, .. } => written_unit(lhs).or_else(|| written_unit(rhs)),
        ExprKind::Tolerance { value, tolerance } => {
            written_unit(value).or_else(|| written_unit(tolerance))
        }
        ExprKind::Name(_) | ExprKind::Call { .. } => None,
    }
}

/// `80 mm`, `3632 mm` or `2.5 Length * Time^-1`: an SI value in `unit`,
/// rounded so that floating-point noise does not show.
fn show_value(si: f64, d: &Dimension, unit: Option<&(String, f64)>) -> String {
    let (v, name) = match unit {
        Some((name, scale)) => (si / scale, name.clone()),
        None if d.is_dimensionless() => (si, String::new()),
        None => (si, d.to_string()),
    };
    let mut text = format!("{v:.6}");
    if text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if text == "-0" {
        text = "0".to_string();
    }
    if name.is_empty() {
        text
    } else {
        format!("{text} {name}")
    }
}

/// `k(τ)` for a quantity type (section 2.9). Callers have checked that τ
/// is a quantity (E0105 otherwise).
fn kind_expr(ty: &Ty) -> KindExpr {
    ty.kind_expr()
        .expect("arithmetic operands are quantity types")
}

/// A pure number: exactly `Q(1)`.
fn is_number(ty: &Ty) -> bool {
    *ty == Ty::Quantity(Dimension::one())
}

#[cfg(test)]
mod tests {
    use crate::analyse;

    const FIG5: &str = include_str!("../../../examples/ok/fig5_panel.fcd");

    /// Params with kinds and a surface, used by many tests below.
    const KINDED: &str = "param t : Thickness = 0.9 m\nparam i : Inset = 1 m\nparam s : Surface\n";

    fn with(extra: &str) -> String {
        format!("{}{}", KINDED, extra)
    }

    fn codes(source: &str) -> Vec<&'static str> {
        analyse(source).diagnostics.iter().map(|d| d.code).collect()
    }

    /// The type of `name` in an accepted program (warnings allowed), as text.
    fn type_of(source: &str, name: &str) -> String {
        let analysis = analyse(source);
        assert!(
            analysis.diagnostics.iter().all(|d| !d.is_error()),
            "should be accepted: {:?}",
            analysis.diagnostics
        );
        let b = analysis
            .bindings
            .iter()
            .find(|b| b.name == name)
            .expect("declared");
        b.ty.to_string()
    }

    fn value_of(source: &str, name: &str) -> f64 {
        let analysis = analyse(source);
        let b = analysis
            .bindings
            .iter()
            .find(|b| b.name == name)
            .expect("declared");
        b.value.expect("value is known").nominal
    }

    // The Fig. 5 program (section 5.6)

    #[test]
    fn fig5_is_accepted_with_inferred_types() {
        assert_eq!(type_of(FIG5, "inset"), "Inset");
        assert_eq!(type_of(FIG5, "offset"), "Length");
        assert_eq!(type_of(FIG5, "panel"), "Solid");
        // Inferred (section 5.2); the kind is kept as a factor (K4).
        assert_eq!(type_of(FIG5, "vol"), "Thickness * Length^2");
        assert_eq!(value_of(FIG5, "thickness"), 0.9);
    }

    #[test]
    fn fig5_swap_is_e0102() {
        let swapped = FIG5.replace("thicken(mid, thickness)", "thicken(mid, inset)");
        assert_eq!(codes(&swapped), vec!["E0102"]);
        assert_eq!(
            analyse(&swapped).diagnostics[0].message,
            "kind mismatch: expected `Thickness`, found `Inset` \
             (both are `Length`, but they mean different things)"
        );
    }

    // Literals and names: T-Lit, T-Num, T-Var

    #[test]
    fn literal_is_normalised_to_si() {
        assert_eq!(type_of("let x = 2.5 mm", "x"), "Length");
        assert!((value_of("let x = 2.5 mm", "x") - 0.0025).abs() < 1e-12);
        assert_eq!(type_of("let n = 42", "n"), "1");
    }

    #[test]
    fn unknown_unit_is_e0104() {
        assert_eq!(codes("let x = 2 parsec"), vec!["E0104"]);
    }

    #[test]
    fn unknown_name_is_e0103() {
        assert_eq!(codes("let y = z"), vec!["E0103"]);
        assert_eq!(codes("let y = x\nlet x = 1"), vec!["E0103"]); // declare before use
    }

    #[test]
    fn duplicate_is_e0107() {
        assert_eq!(codes("let x = 1\nlet x = 2"), vec!["E0107"]);
    }

    // Arithmetic: T-Neg, T-Add, T-Scale, T-Mul, T-Div, T-Pow, T-Tol

    #[test]
    fn add_needs_equal_dimensions() {
        assert!((value_of("let x = 1000 mm + 1 m", "x") - 2.0).abs() < 1e-12);
        assert_eq!(codes("let x = 2 m + 3 s"), vec!["E0101"]);
    }

    #[test]
    fn add_combines_kinds() {
        assert_eq!(type_of(&with("let a = t + 1 mm"), "a"), "Thickness");
        assert_eq!(type_of(&with("let b = t + i"), "b"), "Length");
    }

    // W0101: unrelated kinds in `+`, `-` and comparisons

    /// Two branches of Length (Wall/Span) and two kinds under a common Stress.
    const TREE: &str = "kind WallThickness : Thickness\n\
                        kind BeamSpan : Length\n\
                        kind Stress : Pressure\n\
                        kind BendingStress : Stress\n\
                        kind YieldStress : Stress\n\
                        param w : WallThickness = 0.2 m\n\
                        param b : BeamSpan = 6 m\n\
                        param sb : BendingStress = 90 MPa\n\
                        param fy : YieldStress = 235 MPa\n";

    fn tree(extra: &str) -> String {
        format!("{TREE}{extra}")
    }

    #[test]
    fn adding_unrelated_kinds_is_w0101() {
        assert_eq!(codes(&tree("let x = w + b")), vec!["W0101"]);
        assert_eq!(codes(&tree("let x = w - b")), vec!["W0101"]);
        // Still accepted, with the join as its type.
        assert_eq!(type_of(&tree("let x = w + b"), "x"), "Length");
    }

    #[test]
    fn comparing_unrelated_kinds_is_w0101() {
        assert_eq!(
            codes(&tree("param y : Length = 1 m where w < b")),
            vec!["W0101"]
        );
    }

    #[test]
    fn kinds_with_a_common_kind_do_not_warn() {
        assert_eq!(codes(&tree("let x = sb + fy")), Vec::<&str>::new());
        assert_eq!(type_of(&tree("let x = sb + fy"), "x"), "Stress");
        assert_eq!(
            codes(&tree("param y : Length = 1 m where sb < fy")),
            Vec::<&str>::new()
        );
        // A kind and its own ancestor are related too.
        assert_eq!(codes(&tree("let x = w + w")), Vec::<&str>::new());
    }

    #[test]
    fn a_plain_side_does_not_warn() {
        assert_eq!(codes(&tree("let x = w + 1 mm")), Vec::<&str>::new());
        assert_eq!(
            codes(&tree("param y : Length = 1 m where w > 0 m")),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn deep_subkind_is_accepted_where_its_ancestor_is_expected() {
        let source = tree(
            "kind ExteriorWallThickness : WallThickness\n\
             param e : ExteriorWallThickness = 0.3 m\n\
             param s : Surface\n\
             let p = thicken(s, e)",
        );
        assert_eq!(codes(&source), Vec::<&str>::new());
    }

    #[test]
    fn sibling_subkind_is_e0102() {
        let source = tree("extern needs_span(BeamSpan) -> Length\nlet x = needs_span(w)");
        assert_eq!(codes(&source), vec!["E0102"]);
    }

    #[test]
    fn scaling_keeps_the_kind() {
        assert_eq!(type_of(&with("let a = 2 * t"), "a"), "Thickness");
        assert_eq!(type_of(&with("let b = t / 2"), "b"), "Thickness");
        assert_eq!(value_of("let x = -1.0 m", "x"), -1.0);
    }

    #[test]
    fn mul_div_pow_keep_the_kind() {
        // Decision K4 (replaces K2, which forgot the kind).
        assert_eq!(type_of(&with("let a = t * t"), "a"), "Thickness^2");
        assert_eq!(type_of(&with("let b = 1 / t"), "b"), "Thickness^-1");
        assert_eq!(type_of(&with("let c = t^2"), "c"), "Thickness^2");
        assert_eq!(type_of(&with("let d = t * i"), "d"), "Inset * Thickness");
        assert_eq!(type_of(&with("let e = t / t"), "e"), "1");
        assert_eq!(type_of(&with("let f = t^0"), "f"), "1");
    }

    #[test]
    fn laundering_through_arithmetic_is_e0102() {
        // (inset * thickness) / thickness is an Inset, not a plain length,
        // so A-Kind does not apply and it cannot become a Thickness.
        let source = with("let x : Thickness = (i * t) / t");
        assert_eq!(codes(&source), vec!["E0102"]);
        assert_eq!(type_of(&with("let x = (i * t) / t"), "x"), "Inset");
        assert_eq!(
            codes(&with("let p = thicken(s, (i * t) / t)")),
            vec!["E0102"]
        );
    }

    #[test]
    fn kind_expression_is_a_subtype_of_its_root() {
        // K7 rule 2: an annotation with a plain dimension still works.
        assert_eq!(
            codes(&with("let v : Length^3 = area(s) * t")),
            Vec::<&str>::new()
        );
        assert_eq!(
            codes(&with("let m : Mass = area(s) * t * 2500 [kg/m^3]")),
            Vec::<&str>::new()
        );
    }

    // Design rules: `where` and `check` (decisions K8 and K9)

    #[test]
    fn a_broken_where_is_e0201() {
        assert_eq!(
            codes("param t : Thickness = 80 mm where t > 6 mm and t < 60 mm"),
            vec!["E0201"]
        );
        assert_eq!(
            codes("param t : Thickness = 24 mm where t > 6 mm and t < 60 mm"),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn each_broken_comparison_is_reported() {
        assert_eq!(
            codes("param t : Thickness = 80 mm where t < 60 mm and t < 70 mm"),
            vec!["E0201", "E0201"]
        );
    }

    #[test]
    fn rules_compare_up_to_rounding() {
        // 1000 mm is 1000 * 0.001 in SI, which is not exactly 1.0.
        assert_eq!(
            codes("param t : Thickness = 1000 mm where t <= 1 m and t >= 1 m"),
            Vec::<&str>::new()
        );
        assert_eq!(codes("check 1000 mm == 1 m"), Vec::<&str>::new());
    }

    #[test]
    fn an_unknown_value_is_not_decided() {
        // No default: the rule cannot be decided here, which is not an error.
        assert_eq!(
            codes("param t : Thickness where t > 0 m"),
            Vec::<&str>::new()
        );
        // A call has no known value either.
        assert_eq!(
            codes("param s : Surface\ncheck area(s) > 100 [m^2]"),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn a_where_with_a_tolerance_can_warn() {
        assert_eq!(
            codes("param t : Thickness = 7 mm +/- 2 mm where t > 6 mm"),
            vec!["W0201"]
        );
        assert_eq!(
            codes("param t : Thickness = 5 mm +/- 2 mm where t > 6 mm"),
            vec!["E0202"]
        );
        assert_eq!(
            codes("param t : Thickness = 9 mm +/- 2 mm where t > 6 mm"),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn a_false_check_is_e0202_even_without_tolerance() {
        assert_eq!(codes("check 2 m < 1 m"), vec!["E0202"]);
        assert_eq!(codes("check 1 m < 2 m"), Vec::<&str>::new());
    }

    #[test]
    fn check_is_type_checked_first() {
        assert_eq!(codes("check 1 m < 2 s"), vec!["E0101"]);
        assert_eq!(codes("check x < 2 m"), vec!["E0103"]);
    }

    #[test]
    fn values_carry_their_interval() {
        let analysis = analyse("let x = 3 * (1200 mm +/- 2 mm)");
        let v = analysis.bindings[0].value.expect("known");
        assert!((v.nominal - 3.6).abs() < 1e-12);
        assert!((v.lo - 3.594).abs() < 1e-12 && (v.hi - 3.606).abs() < 1e-12);
    }

    #[test]
    fn messages_show_values_in_the_unit_of_the_rule() {
        let d = analyse("param t : Thickness = 80 mm where t < 60 mm").diagnostics;
        assert_eq!(
            d[0].message,
            "`t` = 80 mm breaks the design rule `t < 60 mm`"
        );
    }

    // Construction order (decision K10, preview)

    const PARTS: &str = "component frame : Solid\ncomponent glazing : Solid\n";

    #[test]
    fn install_on_a_part_not_installed_yet_is_e0301() {
        let wrong = format!("{PARTS}plan facade {{ install glazing on frame; install frame; }}");
        assert_eq!(codes(&wrong), vec!["E0301"]);
        let right = format!("{PARTS}plan facade {{ install frame; install glazing on frame; }}");
        assert_eq!(codes(&right), Vec::<&str>::new());
    }

    #[test]
    fn each_plan_starts_empty() {
        let source =
            format!("{PARTS}plan a {{ install frame; }}\nplan b {{ install glazing on frame; }}");
        assert_eq!(codes(&source), vec!["E0301"]);
    }

    #[test]
    fn unknown_component_is_e0103() {
        assert_eq!(
            codes(&format!(
                "{PARTS}plan p {{ install frame; install sealant on frame; }}"
            )),
            vec!["E0103"]
        );
    }

    // Kind chains in notes (milestone F)

    #[test]
    fn kind_mismatch_has_both_chains_as_notes() {
        let d = analyse(&with("let p = thicken(s, i)")).diagnostics;
        assert_eq!(d[0].code, "E0102");
        assert_eq!(
            d[0].notes,
            vec![
                "Inset → Length",
                "Thickness → Length",
                "They are both `Length`, but neither is a kind of the other."
            ]
        );
        assert_eq!(
            d[0].types,
            Some(("Thickness".to_string(), "Inset".to_string()))
        );
    }

    #[test]
    fn a_too_general_kind_says_so() {
        let source = "kind GlassThickness : Thickness\n\
                      extern laminate(GlassThickness) -> Mass\n\
                      param t : Thickness = 6 mm\n\
                      let m = laminate(t)";
        let d = analyse(source).diagnostics;
        assert_eq!(
            d[0].notes[2],
            "Every `GlassThickness` is a `Thickness`, but not every `Thickness` is a `GlassThickness`."
        );
        assert_eq!(d[0].notes[0], "Thickness → Length");
        assert_eq!(d[0].notes[1], "GlassThickness → Thickness → Length");
    }

    // Named products (decision K6)

    const TORQUE: &str = "kind LeverArm : Length\n\
                          kind Displacement : Length\n\
                          kind Torque = Force * LeverArm\n\
                          kind Work = Force * Displacement\n\
                          param f : Force = 100 N\n\
                          param r : LeverArm = 0.5 m\n\
                          param d : Displacement = 2 m\n";

    fn torque(extra: &str) -> String {
        format!("{TORQUE}{extra}")
    }

    #[test]
    fn a_product_gets_its_name() {
        assert_eq!(type_of(&torque("let m = f * r"), "m"), "Torque");
        assert_eq!(type_of(&torque("let m = r * f"), "m"), "Torque");
        assert_eq!(type_of(&torque("let w = f * d"), "w"), "Work");
        assert_eq!(codes(&torque("let m : Torque = f * r")), Vec::<&str>::new());
    }

    #[test]
    fn torque_is_not_work() {
        assert_eq!(codes(&torque("let w : Work = f * r")), vec!["E0102"]);
        let call = "extern work_done(Work) -> Energy\nlet x = work_done(f * r)";
        assert_eq!(codes(&torque(call)), vec!["E0102"]);
    }

    #[test]
    fn a_plain_energy_can_be_named_once() {
        // A-Kind: a plain quantity of the right dimension receives the kind.
        assert_eq!(
            codes(&torque("param m : Torque = 50 [N*m]")),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn adding_torque_and_work_is_w0101() {
        assert_eq!(codes(&torque("let e = f * r + f * d")), vec!["W0101"]);
        // The plain root: an energy (dimensions print in base dimensions).
        assert_eq!(
            type_of(&torque("let e = f * r + f * d"), "e"),
            "Length^2 * Mass * Time^-2"
        );
    }

    #[test]
    fn invalid_named_products_are_e0110() {
        // Two names for one product.
        assert_eq!(
            codes(&torque("kind Moment = Force * LeverArm")),
            vec!["E0110"]
        );
        // Only another name for a single kind.
        assert_eq!(codes(&torque("kind Arm = LeverArm")), vec!["E0110"]);
        // No kind in it: that is a dimension.
        assert_eq!(codes("kind Energy2 = Force * Length"), vec!["E0110"]);
        // A kind below a named product.
        assert_eq!(codes(&torque("kind Clamp : Torque")), vec!["E0110"]);
    }

    #[test]
    fn named_product_with_unknown_factor_is_e0103() {
        assert_eq!(codes("kind Torque = Force * Arm"), vec!["E0103"]);
    }

    #[test]
    fn a_subkind_factor_gives_a_subtype() {
        // K7 rule 3: Force * GlassThickness <: Force * Thickness.
        let source = "kind GlassThickness : Thickness\n\
                      kind Pull = Force * Thickness\n\
                      param f : Force = 1 N\n\
                      param g : GlassThickness = 6 mm\n\
                      let p : Pull = f * g";
        assert_eq!(codes(source), Vec::<&str>::new());
        // But not the other way round.
        let back = "kind GlassThickness : Thickness\n\
                    kind GlassPull = Force * GlassThickness\n\
                    param f : Force = 1 N\n\
                    param t : Thickness = 6 mm\n\
                    let p : GlassPull = f * t";
        assert_eq!(codes(back), vec!["E0102"]);
    }

    #[test]
    fn geometry_in_arithmetic_is_e0105() {
        assert_eq!(codes(&with("let x = s + 1 m")), vec!["E0105"]);
        assert_eq!(codes(&with("let y = -s")), vec!["E0105"]);
    }

    #[test]
    fn tolerance_needs_the_value_dimension() {
        assert_eq!(type_of("let x = 10 mm +/- 2.5 mm", "x"), "Length");
        assert_eq!(codes("let x = 10 mm +/- 2 s"), vec!["E0101"]);
    }

    // Calls: T-Call

    #[test]
    fn call_with_wrong_dimension_is_e0101() {
        assert_eq!(codes(&with("let p = thicken(s, 2 s)")), vec!["E0101"]);
    }

    #[test]
    fn call_with_plain_literal_for_a_kind_is_e0102() {
        assert_eq!(codes(&with("let p = thicken(s, 0.9 m)")), vec!["E0102"]);
    }

    #[test]
    fn call_with_wrong_geometry_is_e0108() {
        assert_eq!(
            codes(&with("param c : Curve\nlet p = thicken(c, t)")),
            vec!["E0108"]
        );
    }

    #[test]
    fn call_with_wrong_arity_is_e0106() {
        assert_eq!(codes(&with("let a = area(s, s)")), vec!["E0106"]);
    }

    #[test]
    fn unknown_function_is_e0103() {
        assert_eq!(codes("let x = foo(1)"), vec!["E0103"]);
    }

    #[test]
    fn user_subkind_is_accepted() {
        // GlassThickness <: Thickness by S-Kind: user-defined domain concepts.
        let source = "kind GlassThickness : Thickness\n\
                      param g : GlassThickness = 6 mm\n\
                      param s : Surface\n\
                      let p = thicken(s, g)";
        assert_eq!(codes(source), Vec::<&str>::new());
    }

    // Declarations and predicates: D-Param, D-Let, T-Cmp

    #[test]
    fn relabelling_is_e0102() {
        assert_eq!(codes(&with("let x : Thickness = i")), vec!["E0102"]);
    }

    #[test]
    fn param_with_wrong_dimension_is_e0101() {
        assert_eq!(codes("param t : Thickness = 2 s"), vec!["E0101"]);
    }

    #[test]
    fn refinement_needs_equal_dimensions() {
        assert_eq!(
            codes("param t : Thickness = 0.9 m where t > 0 m"),
            Vec::<&str>::new()
        );
        assert_eq!(
            codes("param t : Thickness = 0.9 m where t > 0 s"),
            vec!["E0101"]
        );
    }
}
