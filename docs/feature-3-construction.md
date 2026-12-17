# Feature 3 (preview): construction order

**Preview.** Only one rule is checked. The full design (components as
resources that move through stages, `Fabricated → Installed`, and an
algebra of ordered stages) is PhD work.

## The rule

A plan lists installation steps, in order:

```
component frame   : Solid
component glazing : Solid

plan facade {
  install frame;
  install glazing on frame;
}
```

**Decision K10.** In a plan, `install A on B` requires that `B` was
installed by an earlier step of the **same** plan. Otherwise: E0301. Each
plan starts with nothing installed. A component that is not declared is
E0103, and a component declared twice is E0107.

This is the simplest *typestate* check: each component is in one of two
states, *not installed* or *installed*, and a step may only rely on a
component in the second state.

## Example

`examples/err/install_order.fcd` installs the glazing first:

```
error[E0301]: `glazing` is installed on `frame`, but `frame` is not installed yet
```

## Not checked yet

- Installing a component twice, or never.
- The type after `:` (`Solid`) is not used.
- Stages with an order (`Frame < Glazing < Sealant`), and components as
  linear resources (each one installed exactly once).
