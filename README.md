# FacadeLang

**A typed language for building design: swapping two numbers in a façade program becomes a compile-time error, not a wrong building.**

[**Try it in the browser →**](https://rayaneaboud.dev/facade-lang/) (the checker runs as WebAssembly, with a live 3D preview)

FacadeLang is a research prototype in Rust. It explores one idea from *Programming Languages for the Future of
Design Computation* (Aish, Fisher, Orchard, Torry, Onward! '24): **types can encode what may be built**. Units,
kinds of quantity and tolerances turn type checking into a static feasibility check on a design, before any
simulation or construction.

## The bug it catches

In visual design tools like Dynamo, a façade panel takes three unnamed number sliders: inset, offset, thickness.
Pass the inset where the thickness should go and the program runs silently and builds the wrong panel (paper, Fig. 5).

```fcd
-- expect: E0102
param inset     : Inset     = -1.0 m
param thickness : Thickness =  0.9 m  where thickness > 0 m

let panel = thicken(mid, inset)   -- error E0102: expected Thickness, found Inset
```

Both values are lengths, so a unit checker alone would accept this. FacadeLang also checks the **kind** of quantity
(`Inset`, `Thickness`, `BayWidth`...), which programs can declare for their own domain.

## What a program looks like

```fcd
kind BayWidth    : Length
kind FloorHeight : Length

param bays   : Count       = 8
param bay    : BayWidth    = 1.5 m
param storey : FloorHeight = 3.6 m
param pane   : PaneThickness = 24 mm   where pane > 6 mm and pane < 60 mm

let facade     = grid(cell, bays, floors, bay, storey)
let glass_area = area(vision) * bays * floors        -- inferred: Length^2
let glass_mass = glass_area * pane * 2500 [kg/m^3]   -- inferred: Mass
```

Full examples: [`examples/ok`](examples/ok) (a curtain wall, an office building, a twisting tower) and
[`examples/err`](examples/err) (one bug per file, with its expected error code).

## What is built

| Part | What it does |
|---|---|
| Lexer and parser | Hand-written, with error recovery so one run reports every error; readable messages with [ariadne](https://github.com/zesterer/ariadne) |
| Type checker | Dimensions as an abelian group, units, user-defined kinds with subtyping, and a kind algebra: products keep their kinds (`Force * LeverArm` is a `Torque`, not a `Work`). Design rules (`where pane > 6 mm`) are decided when the values are known, and tolerance stack-ups are checked in the worst case (`check 3 * panel + 2 * joint <= bay`). Construction plans check install order (preview) |
| `facadec` CLI | `facadec check file.fcd`, with exit codes scripts can rely on (0 accepted, possibly with warnings; 1 rejected; 2 usage error) |
| Demo site and playground | Seven animated scenarios driven by the real checker in WebAssembly, a presentation mode (`?present`, arrow keys), and an editor with live diagnostics, inferred types and a 3D preview. Deployed by CI to GitHub Pages |
| VS Code extension | Syntax highlighting and unit completion for `.fcd` files |
| Docs | [Grammar (EBNF)](docs/grammar.md), [typing rules for dimensions and kinds](docs/feature-1-dimensions.md), [tolerances and design rules](docs/feature-2-tolerances.md), [construction order (preview)](docs/feature-3-construction.md), [error codes](docs/errors.md), [architecture](docs/architecture.md) |

## Architecture

```
source ──► tokens ──► AST ──► typed result
        lexer     parser    type checker
        └─ syntax ──┘      └─ semantics ─┘
```

A Cargo workspace whose crate boundaries enforce the layering: `diagnostics` ← `syntax` ← `semantics` ← `cli` / `wasm`.
The core does no I/O; the CLI, the browser playground and the editor extension are thin adapters around it.
Design decisions and the alternatives not taken are written down in [docs/architecture.md](docs/architecture.md).

## Run it

You need two things installed:

- **Rust**, through [rustup](https://rustup.rs). The pinned version in `rust-toolchain.toml` is installed
  automatically on the first `cargo` command.
- **A C linker** (`cc`). Rust uses it to link programs, including the build scripts of dependencies. On
  Ubuntu/Debian: `sudo apt install build-essential`. On macOS: `xcode-select --install`.

Without the C linker, every build stops before reaching FacadeLang:

```
error: linker `cc` not found
  = note: No such file or directory (os error 2)
error: could not compile `serde` (build script) due to 1 previous error
```

Install it, check with `cc --version`, and build again. Then:

```bash
cargo run --bin facadec -- check examples/ok/facade.fcd     # accepted
cargo run --bin facadec -- check examples/err/fig5_swap.fcd # rejected with E0102
cargo test --workspace
```

The toolchain is pinned in `rust-toolchain.toml`. CI runs `cargo fmt --check`, `cargo clippy -D warnings` and the
tests on every push, including a corpus test over every file in `examples/`.

## Status

| Milestone | Status |
|---|---|
| M0 workspace, CLI, CI | done |
| M1 lexer, parser, error messages, editor support | done |
| M2 dimensions, units and kinds (Feature 1) | done |
| M2b kind algebra: kinds kept through `*`, `/`, `^`; named products | done |
| M3 tolerances and design rules (Feature 2): `where` decided, worst-case stack-up | partly done: tolerance dependencies are over-approximated |
| M4 construction plans (Feature 3): install order | preview: one rule (install on an installed part) |
| M5 WASM playground with 3D preview, demo scenarios, presentation mode | done |
| Export to Python, C# and IFC | future work |

207 tests: unit, property and corpus tests over every file in `examples/`.

## License

MIT or Apache-2.0.
