# Feature 2: tolerances and design rules

This document defines the second part of FacadeLang's checking: design rules
(`where` and `check`) are **decided**, not only type-checked, and values
with a tolerance are **intervals**, so a rule can be checked in the worst
case. It builds on Feature 1 (`feature-1-dimensions.md`): every rule here
runs after the typing rules, on programs that are already well-typed.

Sections: 1 intuition · 2 values · 3 design rules · 4 decisions · 5 worked
examples · 6 what is guaranteed · 7 limitations.

## 1. Intuition

A specification says "glass panes between 6 and 60 mm". In FacadeLang that
is a `where` clause:

```
param pane : PaneThickness = 80 mm   where pane > 6 mm and pane < 60 mm
```

Feature 1 checks that `pane > 6 mm` compares two lengths. Feature 2 also
checks that it is **true**: the value is known, so a broken rule is an error
(E0201) before anything is built.

Building parts are not made exactly to size. A panel is 1200 mm ± 2 mm, a
joint 10 mm ± 3 mm. A row of three panels and two joints fits a bay at
nominal size, but does it fit in the **worst case**? Engineers check this by
hand (a *tolerance stack-up*). Feature 2 does it from the program:

```
param panel : PanelWidth = 1200 mm +/- 2 mm
param joint : JointWidth =   10 mm +/- 3 mm
param bay   : BayWidth   = 3625 mm +/- 5 mm

check 3 * panel + 2 * joint <= bay
```

```
warning[W0201]: `3 * panel + 2 * joint <= bay` holds at nominal
  (3620 mm <= 3625 mm), but not in the worst case (3632 mm > 3620 mm)
```

## 2. Values

### 2.1 Known values

Feature 1 already computes the SI value of an expression when it is known
without running geometry (constant folding). Feature 2 makes that value an
interval. A **known value** is a triple

```
v = (n, [lo, hi])      with  lo ≤ n ≤ hi, all in SI
```

where `n` is the **nominal** value (every tolerance at zero) and `[lo, hi]`
contains every value the quantity can take. A value without a tolerance is
**exact**: `lo = n = hi`.

A value is **unknown** if it depends on a `param` without a default, or on a
call (`area(mid)`): the checker cannot see inside an `extern`. Unknown
values make rules undecided, never wrong (3.2).

### 2.2 Arithmetic

The nominal value is computed as usual. The interval uses ordinary
**interval arithmetic** (Moore, 1966):

| Expression | Interval |
|------------|----------|
| literal `v u` | `[v·s, v·s]`, with `s` the scale of `u` |
| `v ± t` | `[lo - |t|, hi + |t|]`, with `|t|` the largest size of `t` |
| `-x` | `[-hi, -lo]` |
| `x + y` | `[x.lo + y.lo, x.hi + y.hi]` |
| `x - y` | `[x.lo - y.hi, x.hi - y.lo]` |
| `x * y` | the smallest and largest of the four products of the bounds |
| `x / y` | `x * (1/y)`; **unknown** if `[y.lo, y.hi]` contains 0 |
| `x ^ n` | exact for one variable: `[-1, 2]²` is `[0, 4]`, not `[-2, 4]` |

Each operation is **sound**: the result interval contains every result of
the operation on values taken from the operand intervals. This is checked by
property tests on random intervals (`crates/semantics/src/value.rs`). An
overflow gives an unknown value.

## 3. Design rules

### 3.1 Syntax

A `where` clause belongs to one `param`. A `check` is a rule on several
values, written on its own:

```ebnf
check_decl = "check" , predicate ;
predicate  = comparison , { "and" , comparison } ;
```

`check` is a keyword. It does not clash with the CLI command
`facadec check`, which is not FacadeLang source.

### 3.2 Deciding a comparison

Each comparison `l ⋈ r` of a predicate is first type-checked (T-Cmp,
Feature 1, section 3.4). If both sides are known, it is then decided. A
predicate `c₁ and … and cₙ` holds for every value exactly when each `cᵢ`
does, so each comparison is decided, and reported, on its own.

For `<` and `<=`, the **worst case** is the largest `l` against the
smallest `r`: `(l.hi, r.lo)`. For `>` and `>=` it is mirrored. A
comparison with `==` holds for every value only if both sides are exact.

| The comparison is… | `where`, exact values | `where` with a tolerance, or `check` |
|--------------------|-----------------------|--------------------------------------|
| true for every value in the intervals | accepted | accepted |
| true at nominal, false in the worst case | — | **W0201**, with the worst-case values |
| false at nominal | **E0201** | **E0202** |
| not decided (a side is unknown) | accepted | accepted |

An undecided rule is not an error: it cannot be checked here, and a later
stage (an exported function, section 7) checks it when the value is known.

### 3.3 Comparing floating-point values

Values are normalised to SI by multiplying by scales such as 0.001, so
`1000 mm` is `1000 × 0.001`, which is not exactly `1.0` in floating point.
Comparisons use a **relative tolerance of 10⁻⁹**: two values whose
difference is at most `10⁻⁹ × max(|a|, |b|)` are equal. So
`check 1000 mm == 1 m` holds, and `t < 1 m` with `t = 1000 mm` is false.

### 3.4 Messages

Messages quote the rule as written and show values in the unit written in
the rule (`60 mm` in `pane < 60 mm`). Without a written unit, lengths are
shown in millimetres, the convention in building design, and other
dimensions in a unit of scale 1 (`N`, `Pa`).

## 4. Decisions

Numbered after the decisions of Feature 1 (K1 to K7). K10 is in
`feature-3-construction.md`.

| Decision | Rule | Why |
|----------|------|-----|
| K8 | A `where` on known, exact values is decided; false is E0201. Unknown values leave the rule undecided, with no error. | Most design inputs have defaults, so most rules can be checked before anything is built; an input without a value is not a mistake |
| K9 | With tolerances, and for every `check`: true for every value is accepted, true at nominal only is W0201, false at nominal is E0202. | The warning promised for a rule that fails only in part of the interval; a design that fails at its own nominal size is an error whatever the tolerances |

K9 differs from the first plan in one case. The plan made E0202 "false for
every value". A rule that is false at nominal but true for *some* values
(for example a row 5 mm too long, with ±10 mm of tolerance) would then have
been only a warning. It is an error here: the message says whether the rule
fails "for every value within the tolerances" or only "at nominal".

## 5. Worked examples

### 5.1 A design rule from the specification

`examples/err/pane_too_thick.fcd`:

```
param pane : PaneThickness = 80 mm   where pane > 6 mm and pane < 60 mm
```

`pane` is exact, 0.080 m. `pane > 6 mm` holds. `pane < 60 mm`: at nominal
0.080 < 0.060 is false, so by K8:

```
error[E0201]: `pane` = 80 mm breaks the design rule `pane < 60 mm`
```

### 5.2 Tolerance stack-up

`examples/warn/stack_up.fcd`. The values, in mm:

| Name | Nominal | Interval |
|------|---------|----------|
| `panel` | 1200 | [1198, 1202] |
| `joint` | 10 | [7, 13] |
| `bay` | 3625 | [3620, 3630] |
| `3 * panel` | 3600 | [3594, 3606] |
| `2 * joint` | 20 | [14, 26] |
| `3 * panel + 2 * joint` | 3620 | [3608, 3632] |

At nominal, 3620 ≤ 3625 holds. The worst case for `<=` is the largest row
against the smallest bay: 3632 > 3620. By K9, W0201.

The example declares `kind ModuleWidth : Length` above the three widths.
Without it, `3 * panel + 2 * joint` adds two kinds with no common kind,
and Feature 1 warns (W0101). The common kind says these widths are meant
to be added and compared.

### 5.3 A row that does not fit at all

`examples/err/row_too_long.fcd`: panels of 1210 ± 2 mm. The row is
3650 mm at nominal, in a 3625 mm bay. Even its smallest value, 3638 mm, is
larger than the largest bay, 3630 mm: E0202, "for every value within the
tolerances".

## 6. What is guaranteed

**Stated, tested, not yet proved formally.** For a well-typed program:

- If a decided rule is accepted with no warning, it holds for every
  combination of values within the declared tolerances. This follows from
  the soundness of interval arithmetic (2.2) and the choice of the worst
  case (3.2). It is checked by property tests, not by a mechanised proof.
- No rule is accepted that is false at nominal.

The checker can give **false warnings**, never a **false acceptance**
(7, dependency problem).

## 7. Limitations

- **The dependency problem.** Interval arithmetic treats each use of a name
  as independent. `x - x` is `[-2t, 2t]`, not `0`. A rule can then warn
  although it always holds. `examples/warn/dependency.fcd` shows it on
  purpose: `panel + (bay - panel) <= bay` is always true, but gets W0201.
  Tracking which tolerances are shared (affine arithmetic, or symbolic
  tolerances) is research question 2 of the proposal.
- **Only worst case.** Tolerances are bounds, not distributions. A
  statistical stack-up (root sum of squares) is not modelled.
- **Unknown values stop the check.** Rules on geometry (`area(mid) > …`)
  and on inputs without a default are not decided.
- **`Tol<T, q>` types are not used yet.** A type such as
  `Tol<Length, 2.5 mm>` is parsed and its tolerance is dimension-checked,
  but it does not yet bound the tolerance of the values given to it.
- **Only `and`.** Predicates have no `or` or `not` (grammar decision D6).
