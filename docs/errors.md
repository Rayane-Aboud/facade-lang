# FacadeLang error codes

Every diagnostic has a stable code. Codes starting with `E` are errors and
reject the program; codes starting with `W` are warnings, which are printed
but leave the program accepted. Tests match on the code, not on the
message text, so messages can improve without breaking tests.

| Range | Pass | Milestone |
|-------|------|-----------|
| E00xx | syntax (lexer, parser) | M1 |
| E01xx, W01xx | Feature 1: dimensions, units, kinds | M2 |
| E02xx, W02xx | Feature 2: tolerances, design rules | M3 |
| E03xx | Feature 3: construction plans (preview) | M4 |

## Syntax errors

| Code | Meaning | Example | Fix |
|------|---------|---------|-----|
| E0001 | unexpected character | `let a = 1 @` | remove it; names are ASCII only (write `um`, not `µm`) |
| E0002 | expected *X*, found *Y* | `param offset = 0.0 m` | add what is expected: here the type, `param offset : Length = 0.0 m` |
| E0003 | a power must be a whole number | `s^2.5` | dimensions need integer exponents |
| E0004 | number too large | `1e999 m` | use a smaller number or a larger unit |
| E0005 | only one tolerance per expression | `x +/- 1 mm +/- 2 mm` | combine in brackets: `(x +/- 1 mm) + (y +/- 2 mm)` |

One mistake can cause a second, follow-up error (a *cascading error*): in
`let a = 1 @ 2`, the lexer drops `@` (E0001), and the parser then finds a
lone `2` (E0002). Fix the first error first.

## Feature 1: dimensions, units, kinds

The typing rules that raise them are in
[`feature-1-dimensions.md`](feature-1-dimensions.md), section 3.6.

| Code | Meaning | Example | Fix |
|------|---------|---------|-----|
| E0101 | dimension mismatch | `2 m + 3 s` | both sides need the same dimension |
| E0102 | kind mismatch | `thicken(mid, inset)` | pass a value of the expected kind, or of a kind below it |
| E0103 | unknown name | `area(srf)` | declare it first |
| E0104 | unknown unit | `3 furlong` | declare it: `unit furlong = 201.168 m` |
| E0105 | not a quantity | `mid + 1 m` with `mid : Surface` | geometry has no arithmetic |
| E0106 | wrong number of arguments | `thicken(mid)` | match the `extern` declaration |
| E0107 | duplicate declaration | `let x = 1` twice | rename one |
| E0108 | type mismatch (other) | a `Curve` where a `Surface` is expected | |
| E0109 | invalid unit declaration | `unit mm = -1 m` | a positive scale, one base unit per base dimension |
| E0110 | invalid named product | `kind Moment = Force * LeverArm` when `Torque` already names it | one name per product; a product needs at least one kind |
| W0101 | two kinds with no common kind combined | `wall + span` | declare a kind above both if this is intended |

## Feature 2: tolerances and design rules

The rules are in [`feature-2-tolerances.md`](feature-2-tolerances.md).

| Code | Meaning | Example | Fix |
|------|---------|---------|-----|
| E0201 | a design rule (`where`) is false for the given value | `param pane : PaneThickness = 80 mm where pane < 60 mm` | change the value or the rule |
| E0202 | a `check`, or a `where` on a value with a tolerance, is false at nominal | `check 3 * panel + 2 * joint <= bay`, row 3650 mm, bay 3625 mm | the design does not meet the rule even without tolerances |
| W0201 | holds at nominal, fails in the worst case | the same check, row 3620 ± 12 mm, bay 3625 ± 5 mm | tighten a tolerance or add clearance; the message gives the worst case |

## Feature 3 (preview): construction plans

The rule is in [`feature-3-construction.md`](feature-3-construction.md).

| Code | Meaning | Example | Fix |
|------|---------|---------|-----|
| E0301 | installed on a component that is not installed yet | `install glazing on frame;` before `install frame;` | reorder the steps |
