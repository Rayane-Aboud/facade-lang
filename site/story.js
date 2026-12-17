// The story: hero, problem, idea, scenarios, and presentation mode.
//
// Every animation is driven by the real checker running in WebAssembly: the
// kind tree, the types, the values, the intervals and the messages all come
// from `analyse(source)`. If the checker changes, the animations change.
// Nothing on screen is a recording or a hand-written figure.

import { ready, analyse } from "./checker.js";

const gsap = window.gsap;
const ScrollTrigger = window.ScrollTrigger;
if (gsap && ScrollTrigger) gsap.registerPlugin(ScrollTrigger);

const SVG = "http://www.w3.org/2000/svg";
const REDUCE = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
const PRESENT = new URLSearchParams(location.search).has("present");
const GITHUB = "https://github.com/Rayane-Aboud/facade-lang/blob/main/examples/";

// ─── Small helpers ──────────────────────────────────────────────────────────

function el(tag, attrs = {}, parent) {
  const node = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
  if (parent) parent.append(node);
  return node;
}

function txt(parent, x, y, text, cls = "", extra = {}) {
  const t = el("text", { x, y, class: cls, ...extra }, parent);
  t.textContent = text;
  return t;
}

function html(tag, cls, text) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text !== undefined) node.textContent = text;
  return node;
}

async function example(file) {
  const response = await fetch(`examples/${file}`);
  if (!response.ok) throw new Error(`could not load examples/${file}`);
  return response.text();
}

const isError = (d) => d.severity !== "warning";
const binding = (result, name) => result.bindings.find((b) => b.name === name);
const parentMap = (result) => new Map(result.kinds.map((k) => [k.kind, k.parent]));

/// `Length^2 * Mass * Time^-2` → `Length²·Mass·Time⁻²`.
function pretty(dimension) {
  const sup = { "-": "⁻", 0: "⁰", 1: "¹", 2: "²", 3: "³", 4: "⁴", 5: "⁵", 6: "⁶", 7: "⁷", 8: "⁸", 9: "⁹" };
  return dimension
    .replace(/\^(-?\d+)/g, (_, n) => [...n].map((c) => sup[c]).join(""))
    .replaceAll(" * ", "·");
}

/// SI metres → "3632 mm".
const mm = (si) => `${Number((si * 1000).toFixed(3))} mm`;

/// Approximate width of monospace text (JetBrains Mono: 0.6 em per glyph).
const textWidth = (text, size = 13) => text.length * size * 0.6;

/// A labelled pill (a token or a tree node), centred on (0, 0).
function pill(parent, label, cls, size = 13) {
  const g = el("g", { class: cls }, parent);
  const w = textWidth(label, size) + 22;
  el("rect", { x: -w / 2, y: -13, width: w, height: 26, rx: 13 }, g);
  txt(g, 0, 0.5, label, "", { "font-size": size, "text-anchor": "middle", "dominant-baseline": "central" });
  g.width = w;
  return g;
}

/// Show diagnostics from the checker, with their notes, in an output box.
function showOutput(box, result, keep = () => true) {
  box.replaceChildren();
  const ds = result.diagnostics.filter(keep);
  if (ds.length === 0) {
    box.className = "checker-output ok";
    box.textContent = "✓ accepted by the checker";
    return;
  }
  box.className = `checker-output ${ds.some(isError) ? "error" : "warning"}`;
  for (const d of ds) {
    const line = html("div", "line");
    line.append(html("span", "code", d.code), document.createTextNode(d.message));
    for (const note of d.notes ?? []) line.append(html("span", "note", note));
    box.append(line);
  }
}

// ─── The kind tree, drawn the same way everywhere ───────────────────────────

function chainOf(parents, name) {
  const chain = [name];
  while (parents.has(chain.at(-1))) chain.push(parents.get(chain.at(-1)));
  return chain;
}

/// Draw the part of the kind tree above `names`: roots (plain dimensions) at
/// the top, kinds below. Returns each node's position and group, and the
/// edge (path) from each kind to its parent.
function drawTree(svg, parents, names, { x, y, width, step = 62 }) {
  const nodes = new Set(names.flatMap((n) => chainOf(parents, n)));
  const children = new Map();
  const roots = [];
  for (const n of nodes) {
    const p = parents.get(n);
    if (p && nodes.has(p)) {
      if (!children.has(p)) children.set(p, []);
      children.get(p).push(n);
    } else {
      roots.push(n);
    }
  }
  for (const list of children.values()) list.sort();
  // Tidy layout: leaves get equal slots, parents sit above their children.
  const slot = new Map();
  let leaves = 0;
  const depth = new Map();
  const place = (n, d) => {
    depth.set(n, d);
    const kids = children.get(n) ?? [];
    if (kids.length === 0) slot.set(n, leaves++);
    else {
      kids.forEach((k) => place(k, d + 1));
      slot.set(n, (slot.get(kids[0]) + slot.get(kids.at(-1))) / 2);
    }
  };
  roots.sort().forEach((r) => place(r, 0));
  const unit = width / Math.max(leaves, 1);
  const pos = new Map();
  for (const n of nodes) pos.set(n, { x: x + unit * (slot.get(n) + 0.5), y: y + depth.get(n) * step });

  const root = el("g", { class: "tree" }, svg);
  const edgeLayer = el("g", { class: "edges" }, root);
  const nodeLayer = el("g", { class: "nodes" }, root);
  const edges = new Map();
  for (const n of nodes) {
    const p = parents.get(n);
    if (!p || !nodes.has(p)) continue;
    const a = pos.get(p);
    const b = pos.get(n);
    const my = (a.y + b.y) / 2;
    edges.set(n, el("path", { class: "edge", d: `M${a.x},${a.y + 13} C${a.x},${my} ${b.x},${my} ${b.x},${b.y - 13}` }, edgeLayer));
  }
  const groups = new Map();
  for (const n of nodes) {
    const g = pill(nodeLayer, n, roots.includes(n) ? "node root" : "node");
    const { x: nx, y: ny } = pos.get(n);
    g.setAttribute("transform", `translate(${nx},${ny})`);
    groups.set(n, g);
  }
  return { pos, edges, groups, roots };
}

/// Prepare a path to be drawn by animating its dash offset.
function drawable(path) {
  const length = path.getTotalLength();
  path.style.strokeDasharray = `${length}`;
  path.style.strokeDashoffset = `${length}`;
  return path;
}

/// The edges of a chain, from `name` up to its root.
function chainEdges(tree, parents, name) {
  return chainOf(parents, name)
    .map((n) => tree.edges.get(n))
    .filter(Boolean);
}

/// Copies of the edges, drawn over them, to light a chain up.
function lit(tree, parents, name, cls = "edge lit") {
  return chainEdges(tree, parents, name).map((edge) => {
    const copy = edge.cloneNode();
    copy.setAttribute("class", cls);
    edge.parentNode.append(copy);
    return drawable(copy);
  });
}

// ─── Scenarios: shared frame, steps and controls ────────────────────────────

const PLAYERS = new Map(); // section → play()

/// Build a scenario section. `build(ctx)` adds the animation to `ctx.tl`;
/// `ctx.step(i)` marks where step i starts.
function scenario(def) {
  const section = html("section", "scene scenario");
  section.id = `scenario-${def.id}`;
  section.dataset.scene = "";
  const grid = html("div", "grid");
  section.append(grid);

  const text = html("div", "col-text");
  const label = html("p", "label-section number", def.number);
  if (def.preview) label.append(html("span", "preview-tag", "preview"));
  text.append(label, html("h2", "", def.title), html("p", "", def.lead));
  const steps = html("ol", "steps");
  for (const s of def.steps) steps.append(html("li", "", s.text));
  text.append(steps);

  const controls = html("div", "stage-controls");
  const play = button("Play", true);
  const next = button("Step", true);
  const replay = button("Replay", true);
  const ruleToggle = button("Show the rule");
  ruleToggle.setAttribute("aria-pressed", "false");
  const open = button("Open in the playground");
  controls.append(play, next, replay, ruleToggle, open);
  const ruleBox = html("div", "rule-box");
  ruleBox.hidden = true;
  text.append(controls, ruleBox);

  const stage = html("div", "col-stage");
  const svg = el("svg", { class: "stage", viewBox: def.viewBox ?? "0 0 680 400", role: "img" });
  svg.setAttribute("aria-label", def.title);
  const out = html("div", "checker-output");
  out.setAttribute("aria-live", "polite");
  stage.append(svg);
  if (def.extra) stage.append(def.extra);
  stage.append(out);
  if (def.file) {
    const src = html("p", "links-line");
    const a = html("a", "", `examples/${def.file}`);
    a.href = GITHUB + def.file;
    src.append("Source: ", a);
    stage.append(src);
  }
  grid.append(text, stage);

  let current = -1;
  const setStep = (i) => {
    current = i;
    [...steps.children].forEach((li, k) => {
      li.classList.toggle("current", k === i);
      li.classList.toggle("done", k < i);
    });
    ruleBox.textContent = def.steps[Math.max(i, 0)].rule ?? "";
  };
  setStep(0);

  const tl = gsap ? gsap.timeline({ paused: true }) : null;
  const ctx = {
    svg,
    out,
    tl,
    step(i) {
      tl.addLabel(`s${i}`);
      tl.call(setStep, [i], `s${i}`);
    },
  };

  ruleToggle.addEventListener("click", () => {
    const on = ruleToggle.getAttribute("aria-pressed") !== "true";
    ruleToggle.setAttribute("aria-pressed", String(on));
    ruleBox.hidden = !on;
  });
  open.addEventListener("click", async () => {
    const detail = def.file ? { file: def.file } : { source: await def.source() };
    window.dispatchEvent(new CustomEvent("facadelang:load", { detail }));
  });

  const run = async () => {
    await def.build(ctx);
    if (!tl) return;
    // Classes set while playing (bad, on, meet) are reset on every restart.
    const classes = [...svg.querySelectorAll("[class]")].map((e) => [e, e.getAttribute("class")]);
    const restart = () => {
      for (const [e, c] of classes) e.setAttribute("class", c);
      tl.restart();
    };
    if (REDUCE) {
      tl.progress(1);
      [...steps.children].forEach((li) => li.classList.add("done"));
      return;
    }
    play.addEventListener("click", () => (tl.progress() === 1 ? restart() : tl.play()));
    replay.addEventListener("click", restart);
    next.addEventListener("click", () => {
      tl.pause();
      const label = `s${current + 1}`;
      if (tl.labels[label] !== undefined && tl.time() >= tl.labels[`s${current}`]) {
        tl.tweenTo(label);
      } else {
        tl.tweenTo(tl.duration());
      }
    });
    PLAYERS.set(section, restart);
    if (!PRESENT && ScrollTrigger) {
      ScrollTrigger.create({ trigger: section, start: "top 55%", once: true, onEnter: () => tl.play() });
    }
  };
  return { section, run };

  function button(label, motionOnly = false) {
    const b = html("button", "button small", label);
    b.type = "button";
    if (motionOnly) b.dataset.motionOnly = "";
    return b;
  }
}

// ─── Scenario 1: the swapped panel ──────────────────────────────────────────

function swapScenario() {
  const file = "err/fig5_swap.fcd";
  return scenario({
    id: "swap",
    number: "01 · Kinds",
    title: "An inset is not a thickness.",
    lead: "The bug of the paper: the inset is passed where the thickness should go. Both are lengths, so a unit checker accepts it. The kind tree does not.",
    file,
    steps: [
      { text: "The value `inset` goes to `thicken`, whose second input must be a Thickness.", rule: "T-Call needs  τ <: σ  for each argument:\n  Inset <: Thickness ?" },
      { text: "Its kind goes up the tree: Inset → Length.", rule: "S-Kind:  k <: parent(k)\n  Inset <: Length" },
      { text: "The slot’s kind goes up the tree: Thickness → Length.", rule: "S-Kind:  Thickness <: Length" },
      { text: "The two paths meet only at Length, the plain dimension. Neither is a kind of the other.", rule: "No chain of S-Kind and S-Trans\nleads from Inset to Thickness." },
      { text: "The checker stops: E0102. Nothing is built.", rule: "T-Call fails, both are Length:\n  E0102 kind mismatch" },
    ],
    async build({ svg, out, tl, step }) {
      const result = analyse(await example(file));
      const d = result.diagnostics.find((x) => x.code === "E0102");
      showOutput(out, result);
      const parents = parentMap(result);
      const [expected, found] = [d.expected, d.found];

      // The call, with its typed slot.
      txt(svg, 330, 58, "thicken( mid ,", "", { "text-anchor": "end", "font-size": 18 });
      const slotW = textWidth(expected, 13) + 40;
      const slot = el("rect", { class: "slot", x: 342, y: 38, width: slotW, height: 30, rx: 15 }, svg);
      txt(svg, 342 + slotW / 2, 54, expected, "t-kind", { "text-anchor": "middle", "dominant-baseline": "central" });
      txt(svg, 350 + slotW, 58, ")", "", { "font-size": 18 });

      const tree = drawTree(svg, parents, [expected, found], { x: 140, y: 200, width: 400, step: 120 });
      const token = pill(svg, `inset : ${found}`, "token", 12.5);
      token.setAttribute("transform", "translate(90,130)");

      const up = lit(tree, parents, found, "edge lit-bad");
      const upSlot = lit(tree, parents, expected);
      const root = tree.groups.get(chainOf(parents, found).at(-1));

      out.style.opacity = 0;
      step(0);
      tl.to(token, { x: 342 + slotW / 2, y: 54, duration: 1, ease: "power2.inOut" });
      step(1);
      tl.call(() => tree.groups.get(found).classList.add("bad"));
      tl.to(up, { strokeDashoffset: 0, duration: 0.7 });
      step(2);
      tl.call(() => tree.groups.get(expected).classList.add("on"));
      tl.to(upSlot, { strokeDashoffset: 0, duration: 0.7 });
      step(3);
      tl.call(() => root.classList.add("meet"));
      tl.fromTo(root, { scale: 1, transformOrigin: "50% 50%" }, { scale: 1.18, duration: 0.25, yoyo: true, repeat: 1 });
      step(4);
      tl.call(() => {
        token.classList.add("bad");
        slot.classList.add("bad");
      });
      tl.to(token, { x: "-=10", duration: 0.07, yoyo: true, repeat: 5 });
      tl.to(out, { opacity: 1, duration: 0.4 });
    },
  });
}

// ─── Scenario 2: subtyping, up is allowed, sideways is not ──────────────────

const SUBTYPING = `-- Up the chain is allowed, sideways is not.
kind GlassThickness : Thickness

param mid   : Surface
param glass : GlassThickness = 8 mm
param inset : Inset          = -1.0 m

let pane  = thicken(mid, glass)   -- accepted: a GlassThickness is a Thickness
let panel = thicken(mid, inset)   -- E0102: an Inset is not
`;

function subtypingScenario() {
  return scenario({
    id: "subtyping",
    number: "02 · Subtyping",
    title: "Up the chain is allowed, sideways is not.",
    lead: "A glass thickness is a kind of thickness, so it is accepted where a thickness is expected. An inset sits on another branch of the tree.",
    source: async () => SUBTYPING,
    steps: [
      { text: "Two values are passed where a Thickness is expected: a GlassThickness and an Inset.", rule: "T-Call:  τ <: Thickness ?" },
      { text: "GlassThickness walks up its chain and reaches Thickness: accepted.", rule: "S-Kind:  GlassThickness <: Thickness" },
      { text: "Inset would have to move sideways to reach Thickness. No rule allows that.", rule: "Inset <: Length, and Length has no parent:\nno derivation of  Inset <: Thickness" },
      { text: "The first call is accepted; the second is E0102.", rule: "E0102 kind mismatch, on the second call only" },
    ],
    async build({ svg, out, tl, step }) {
      const result = analyse(SUBTYPING);
      showOutput(out, result);
      const parents = parentMap(result);
      const tree = drawTree(svg, parents, ["GlassThickness", "Inset"], { x: 120, y: 70, width: 440, step: 120 });
      const target = tree.pos.get("Thickness");
      const glassAt = tree.pos.get("GlassThickness");
      const insetAt = tree.pos.get("Inset");

      const upEdge = drawable(el("path", { class: "edge lit", d: `M${glassAt.x},${glassAt.y - 13} L${target.x},${target.y + 13}` }, svg));
      const glass = pill(svg, "glass", "token", 12.5);
      glass.setAttribute("transform", `translate(${glassAt.x},${glassAt.y + 44})`);
      const inset = pill(svg, "inset", "token", 12.5);
      inset.setAttribute("transform", `translate(${insetAt.x},${insetAt.y + 44})`);
      const midX = (insetAt.x + target.x) / 2;
      const sideways = (
        el("path", { class: "wire bad", "stroke-dasharray": "5 4", d: `M${insetAt.x + 40},${insetAt.y} Q${midX},${insetAt.y - 50} ${target.x - 56},${target.y}` }, svg)
      );
      const cross = txt(svg, midX, insetAt.y - 40, "✗", "t-bad", { "font-size": 24, "text-anchor": "middle", opacity: 0 });
      const tick = txt(svg, target.x + 70, target.y + 50, "✓ accepted", "t-ok", { "text-anchor": "start", opacity: 0 });
      out.style.opacity = 0;

      step(0);
      tl.from([glass, inset], { opacity: 0, y: "+=12", duration: 0.5, stagger: 0.15 });
      step(1);
      tl.to(upEdge, { strokeDashoffset: 0, duration: 0.6 });
      tl.to(glass, { x: target.x, y: target.y + 40, duration: 0.8, ease: "power2.inOut" }, "<");
      tl.call(() => tree.groups.get("Thickness").classList.add("on"));
      tl.to(tick, { opacity: 1, duration: 0.3 });
      step(2);
      tl.fromTo(sideways, { opacity: 0 }, { opacity: 1, duration: 0.6 });
      tl.to(inset, { x: insetAt.x - 40, duration: 0.5, ease: "power1.out" }, "<");
      tl.call(() => inset.classList.add("bad"));
      tl.to(inset, { x: insetAt.x, duration: 0.4, ease: "back.out(3)" });
      tl.to(cross, { opacity: 1, duration: 0.3 }, "<");
      step(3);
      tl.to(out, { opacity: 1, duration: 0.4 });
    },
  });
}

// ─── Scenario 3: laundering, fixed by the kind algebra ──────────────────────

function launderingScenario() {
  const file = "err/laundering.fcd";
  const PARTS = `param inset     : Inset     = -1.0 m
param thickness : Thickness =  0.9 m
let product = inset * thickness
let back    = product / thickness
`;
  return scenario({
    id: "laundering",
    number: "03 · The kind algebra",
    title: "Arithmetic keeps the meaning.",
    lead: "Before the kind algebra, multiplying forgot the kinds, so an inset could come back from a calculation as a thickness. Now the kinds are carried through the arithmetic.",
    file,
    viewBox: "0 0 680 420",
    steps: [
      { text: "Before: `*` forgot the kinds. The inset became a plain length².", rule: "Old rule (K2, replaced):\n  Γ ⊢ e₁ * e₂ : Q(dim τ₁ · dim τ₂)" },
      { text: "A plain length may receive any kind: it came back as a Thickness. Laundered.", rule: "A-Kind:  dim(σ) = d  ⟹  Q(d) ◁ σ" },
      { text: "Now: the kinds stack as factors, Inset · Thickness.", rule: "T-Mul (K4):\n  Γ ⊢ e₁ * e₂ : norm(k(τ₁) · k(τ₂))" },
      { text: "Dividing by the thickness cancels one factor. What remains is an Inset.", rule: "T-Div (K4):\n  Γ ⊢ e₁ / e₂ : norm(k(τ₁) · k(τ₂)⁻¹)" },
      { text: "An Inset cannot be declared a Thickness: E0102.", rule: "A-Kind needs a plain Q(d); A-Sub needs Inset <: Thickness.\nNeither holds: E0102." },
    ],
    async build({ svg, out, tl, step }) {
      const result = analyse(await example(file));
      showOutput(out, result);
      const parts = analyse(PARTS);
      const product = binding(parts, "product").type.split(" * ");
      const back = binding(parts, "back").type;

      // Lane titles and operation columns.
      txt(svg, 24, 40, "BEFORE · rule K2, replaced", "t-small", { "letter-spacing": "0.12em" });
      txt(svg, 24, 230, "WITH THE KIND ALGEBRA · K4", "t-small t-kind", { "letter-spacing": "0.12em" });
      el("line", { x1: 24, x2: 656, y1: 200, y2: 200, class: "tick" }, svg);
      const cols = [80, 250, 420, 590];
      for (const [i, op] of ["inset", "* thickness", "/ thickness", ": Thickness"].entries()) {
        txt(svg, cols[i], 78, op, "t-small", { "text-anchor": "middle" });
        txt(svg, cols[i], 268, op, "t-small", { "text-anchor": "middle" });
      }

      // Before: one token whose label fades and is replaced.
      const old1 = pill(svg, "Inset", "token", 12.5);
      old1.setAttribute("transform", `translate(${cols[0]},120)`);
      const plain = pill(svg, "Length", "token plain", 12.5);
      plain.setAttribute("transform", `translate(${cols[2]},120)`);
      const relabel = pill(svg, "Thickness", "token", 12.5);
      relabel.setAttribute("transform", `translate(${cols[3]},120)`);
      const wrong = txt(svg, cols[3], 160, "accepted, wrongly", "t-small t-bad", { "text-anchor": "middle" });

      // Now: stacked factors, one cancelled.
      const factors = product.map((k, i) => {
        const g = pill(svg, k, "token", 12.5);
        g.setAttribute("transform", `translate(${cols[1]},${300 + i * 32})`);
        return g;
      });
      const start = pill(svg, "Inset", "token", 12.5);
      start.setAttribute("transform", `translate(${cols[0]},300)`);
      const remains = pill(svg, back, "token", 12.5);
      remains.setAttribute("transform", `translate(${cols[2]},300)`);
      const rejected = pill(svg, back, "token bad", 12.5);
      rejected.setAttribute("transform", `translate(${cols[3]},300)`);
      const no = txt(svg, cols[3], 344, "E0102", "t-small t-bad", { "text-anchor": "middle" });
      const cancelled = factors.find((g) => g.textContent === "Thickness");

      tl.set([plain, relabel, wrong, ...factors, remains, rejected, no], { opacity: 0 });
      out.style.opacity = 0;
      step(0);
      tl.to(old1, { x: cols[1], duration: 0.6 });
      tl.to(old1, { opacity: 0, duration: 0.3 });
      tl.to(plain, { opacity: 1, duration: 0.3 }, "<");
      step(1);
      tl.to(relabel, { opacity: 1, duration: 0.4 });
      tl.to(wrong, { opacity: 1, duration: 0.3 });
      step(2);
      tl.to(start, { x: cols[1], duration: 0.6 });
      tl.to(start, { opacity: 0, duration: 0.2 });
      tl.to(factors, { opacity: 1, duration: 0.3, stagger: 0.1 }, "<");
      step(3);
      if (cancelled) tl.to(cancelled, { opacity: 0.15, duration: 0.4 });
      tl.to(remains, { opacity: 1, duration: 0.4 });
      step(4);
      tl.to(rejected, { opacity: 1, duration: 0.3 });
      tl.to(rejected, { x: "-=8", duration: 0.07, yoyo: true, repeat: 5 });
      tl.to(no, { opacity: 1, duration: 0.3 });
      tl.to(out, { opacity: 1, duration: 0.4 });
    },
  });
}

// ─── Scenario 4: torque is not work ─────────────────────────────────────────

function torqueScenario() {
  const file = "err/torque_for_work.fcd";
  return scenario({
    id: "torque",
    number: "04 · Named products",
    title: "Torque is not work.",
    lead: "Both are a force times a length, both are measured in N·m. A unit checker cannot tell them apart. FacadeLang names each product, and keeps them apart.",
    file,
    steps: [
      { text: "A force times a lever arm is a torque.", rule: "kind Torque = Force * LeverArm\nT-Mul:  Force · LeverArm = Torque" },
      { text: "A force times a displacement is work.", rule: "kind Work = Force * Displacement" },
      { text: "Both have the same dimension. Only their kinds differ.", rule: "dim is a homomorphism, and many-to-one:\n  dim(Torque) = dim(Work)" },
      { text: "Passing the torque where work is expected is rejected: E0102.", rule: "T-Call:  Torque <: Work fails\n  E0102 kind mismatch" },
    ],
    async build({ svg, out, tl, step }) {
      const source = await example(file);
      const result = analyse(source);
      showOutput(out, result);
      // The same program, with a work computed too, for its real type.
      const both = analyse(`${source}\nparam move : Displacement = 2 m\nlet lifting = pull * move\n`);
      const torque = binding(both, "tightening");
      const work = binding(both, "lifting");

      txt(svg, 410, 300, "lift_energy(", "", { "text-anchor": "end", "font-size": 16 });
      const slotW = textWidth(work.type) + 40;
      const slot = el("rect", { class: "slot", x: 418, y: 286, width: slotW, height: 28, rx: 14 }, svg);
      txt(svg, 418 + slotW / 2, 300, work.type, "t-kind", { "text-anchor": "middle", "dominant-baseline": "central" });
      txt(svg, 424 + slotW, 304, ")", "", { "font-size": 16 });
      const row = (y, a, b, result) => {
        const ga = pill(svg, a, "token plain", 12.5);
        ga.setAttribute("transform", `translate(80,${y})`);
        txt(svg, 150, y + 5, "×", "", { "text-anchor": "middle", "font-size": 18 });
        const gb = pill(svg, b, "token", 12.5);
        gb.setAttribute("transform", `translate(230,${y})`);
        const arrow = txt(svg, 320, y + 5, "→", "", { "text-anchor": "middle", "font-size": 18 });
        const gr = pill(svg, result.type, "token", 13);
        gr.setAttribute("transform", `translate(410,${y})`);
        const dim = txt(svg, 410, y + 34, pretty(result.dimension), "t-small", { "text-anchor": "middle" });
        return { ga, gb, arrow, gr, dim };
      };
      const t = row(80, "Force", "LeverArm", torque);
      const w = row(200, "Force", "Displacement", work);
      const same = txt(svg, 520, 145, "same dimension", "t-small", { "text-anchor": "start" });
      const brace = el("path", { class: "wire", d: "M490,95 Q530,140 490,215" }, svg);

      tl.set([t.arrow, t.gr, t.dim, w.arrow, w.gr, w.dim, same, brace], { opacity: 0 });
      out.style.opacity = 0;
      step(0);
      tl.to([t.arrow, t.gr], { opacity: 1, duration: 0.4, stagger: 0.15 });
      step(1);
      tl.to([w.arrow, w.gr], { opacity: 1, duration: 0.4, stagger: 0.15 });
      step(2);
      tl.to([t.dim, w.dim, brace, same], { opacity: 1, duration: 0.4, stagger: 0.1 });
      // A copy of the torque travels to the slot; the original stays.
      const mover = pill(svg, torque.type, "token", 13);
      mover.setAttribute("transform", "translate(410,80)");
      tl.set(mover, { opacity: 0 }, 0);
      step(3);
      tl.set(mover, { opacity: 1 });
      tl.to(mover, { x: 418 + slotW / 2, y: 300, duration: 0.9, ease: "power2.inOut" });
      tl.call(() => {
        mover.classList.add("bad");
        slot.classList.add("bad");
      });
      tl.to(mover, { x: "-=8", duration: 0.07, yoyo: true, repeat: 5 });
      tl.to(out, { opacity: 1, duration: 0.4 });
    },
  });
}

// ─── Scenario 5: a design rule from the specification ───────────────────────

function ruleScenario() {
  const file = "err/pane_too_thick.fcd";
  const extra = html("div", "control-row");
  extra.dataset.motionOnly = "";
  const label = html("label", "", "Try a pane thickness");
  const input = document.createElement("input");
  input.type = "range";
  input.min = "0";
  input.max = "100";
  input.step = "1";
  const shown = html("span", "", "");
  extra.append(label, input, shown);

  return scenario({
    id: "rule",
    number: "05 · Design rules",
    title: "The specification, checked before anything is built.",
    lead: "A design rule from the specification is written next to the input it constrains. When the value is known, the checker decides the rule.",
    file,
    extra,
    steps: [
      { text: "The specification allows glass panes from 6 to 60 mm. The rule is written next to the input.", rule: "param pane : PaneThickness = v  where pane > 6 mm and pane < 60 mm" },
      { text: "At 24 mm, the rule holds.", rule: "K8: the value is known, so the rule is decided:\n  24 mm < 60 mm is true" },
      { text: "At 80 mm, it breaks: E0201, with the value.", rule: "K8: false for a known, exact value:\n  E0201 design rule broken" },
    ],
    async build({ svg, out, tl, step }) {
      const source = await example(file);
      const [, lo, hi] = source.match(/pane > ([\d.]+) mm and pane < ([\d.]+) mm/).map(Number);
      const withValue = (v) => source.replace(/(param pane\s*:\s*PaneThickness\s*=\s*)[\d.]+ mm/, `$1${v} mm`);

      // A ruler from 0 to 100 mm, with the allowed range.
      const x = (v) => 60 + v * 5.6;
      el("line", { x1: x(0), x2: x(100), y1: 230, y2: 230, class: "bayline" }, svg);
      for (let v = 0; v <= 100; v += 10) {
        el("line", { x1: x(v), x2: x(v), y1: 230, y2: v % 50 === 0 ? 244 : 238, class: "tick" }, svg);
        txt(svg, x(v), 262, `${v}`, "t-small", { "text-anchor": "middle" });
      }
      txt(svg, x(100) + 10, 262, "mm", "t-small");
      el("rect", { class: "range", x: x(lo), y: 206, width: x(hi) - x(lo), height: 24 }, svg);
      txt(svg, (x(lo) + x(hi)) / 2, 198, `allowed: ${lo} – ${hi} mm`, "t-small t-ok", { "text-anchor": "middle" });
      const marker = el("g", {}, svg);
      el("line", { x1: 0, x2: 0, y1: 120, y2: 230, class: "wire" }, marker);
      el("circle", { cx: 0, cy: 230, r: 6, fill: "var(--ink)" }, marker);
      const big = txt(svg, 0, 108, "", "t-big", { "text-anchor": "middle" });
      const verdict = txt(svg, 340, 330, "", "", { "text-anchor": "middle", "font-size": 15 });

      let last = null;
      const update = (v) => {
        v = Math.round(v);
        if (v === last) return;
        last = v;
        const result = analyse(withValue(v));
        showOutput(out, result);
        const broken = result.diagnostics.some(isError);
        marker.setAttribute("transform", `translate(${x(v)},0)`);
        big.setAttribute("x", x(v));
        big.textContent = `${v} mm`;
        big.setAttribute("class", `t-big ${broken ? "t-bad" : ""}`);
        verdict.textContent = broken ? result.diagnostics.find(isError).code + " · the rule is broken" : "the rule holds";
        verdict.setAttribute("class", broken ? "t-bad" : "t-ok");
        input.value = v;
        shown.textContent = `${v} mm`;
      };
      input.addEventListener("input", () => update(Number(input.value)));

      const proxy = { v: 24 };
      update(24);
      step(0);
      tl.to(proxy, { v: 24, duration: 0.8 });
      step(1);
      tl.to(proxy, { v: 24, duration: 0.8, onStart: () => update(24) });
      step(2);
      tl.to(proxy, { v: 80, duration: 2, ease: "power1.inOut", onUpdate: () => update(proxy.v) });
      if (REDUCE) update(80);
    },
  });
}

// ─── Scenario 6: tolerance stack-up ─────────────────────────────────────────

function stackScenario() {
  const file = "warn/stack_up.fcd";
  const big = html("div", "");
  big.append(html("p", "big-number warn", ""), html("p", "big-caption", ""));
  const toggle = html("button", "button small", "Nominal / worst case");
  toggle.type = "button";
  toggle.setAttribute("aria-pressed", "true");
  const extra = html("div", "");
  extra.append(big, toggle);

  return scenario({
    id: "stack",
    number: "06 · Tolerances",
    title: "It fits at nominal. Not in the worst case.",
    lead: "Three panels and two joints must fit a bay. Each part has a tolerance. The checker adds them up the way an engineer does by hand: in the worst case.",
    file,
    extra,
    viewBox: "0 0 680 420",
    steps: [
      { text: "At nominal size, the row fits the bay.", rule: "Each value is an interval [lo, hi] with a nominal value.\nAt nominal:  row ≤ bay  holds." },
      { text: "Each panel grows to its largest size.", rule: "Interval arithmetic:\n  3 · [1198, 1202] = [3594, 3606]" },
      { text: "The joints grow too: the row reaches its worst case.", rule: "[a, b] + [c, d] = [a + c, b + d]" },
      { text: "The bay may also be at its smallest. The row runs past the edge: W0201.", rule: "K9: true at nominal, false in the worst case\n  (largest row, smallest bay): W0201" },
    ],
    async build({ svg, out, tl, step }) {
      const result = analyse(await example(file));
      showOutput(out, result);
      const [panel, joint, bay] = ["panel", "joint", "bay"].map((n) => binding(result, n));
      const order = [panel, joint, panel, joint, panel];
      const nominalRow = order.reduce((s, b) => s + b.value, 0);
      const worstRow = order.reduce((s, b) => s + b.interval[1], 0);
      const bayMin = bay.interval[0];

      // Top: the bay to scale.
      const X0 = 40;
      const scale = 600 / bay.interval[1];
      txt(svg, X0, 34, "THE BAY, TO SCALE", "t-small", { "letter-spacing": "0.12em" });
      el("line", { x1: X0, x2: X0, y1: 50, y2: 120, class: "bayline" }, svg);
      el("line", { x1: X0 + bay.value * scale, x2: X0 + bay.value * scale, y1: 50, y2: 120, class: "bayline" }, svg);
      let at = X0;
      for (const b of order) {
        el("rect", { class: "part", x: at, y: 66, width: b.value * scale, height: 38 }, svg);
        at += b.value * scale;
      }

      // Bottom: a zoom on the edge of the bay, where the millimetres matter.
      const lo = bayMin - 30e-3;
      const hi = worstRow + 15e-3;
      const zx = (v) => X0 + ((v - lo) / (hi - lo)) * 600;
      txt(svg, X0, 168, "ZOOM ON THE EDGE", "t-small", { "letter-spacing": "0.12em" });
      el("line", { x1: X0, x2: 640, y1: 300, y2: 300, class: "tick" }, svg);
      for (let v = Math.ceil(lo * 200) / 200; v <= hi; v += 0.005) {
        el("line", { x1: zx(v), x2: zx(v), y1: 300, y2: 306, class: "tick" }, svg);
        txt(svg, zx(v), 322, `${Math.round(v * 1000)}`, "t-small", { "text-anchor": "middle" });
      }
      txt(svg, 646, 322, "mm", "t-small");
      // The bay edge: nominal, and its smallest value.
      el("line", { x1: zx(bay.value), x2: zx(bay.value), y1: 190, y2: 300, class: "bayline" }, svg);
      txt(svg, zx(bay.value) + 6, 202, `bay ${mm(bay.value)}`, "t-small");
      const bayLow = el("line", { x1: zx(bayMin), x2: zx(bayMin), y1: 190, y2: 300, class: "bayline", "stroke-dasharray": "4 3" }, svg);
      const bayLowText = txt(svg, zx(bayMin) - 6, 202, `smallest bay ${mm(bayMin)}`, "t-small", { "text-anchor": "end" });
      // The end of the row, as a bar that grows.
      const row = el("rect", { class: "part", x: X0, y: 236, width: zx(nominalRow) - X0, height: 34 }, svg);
      const over = el("rect", { class: "band over", x: zx(bayMin), y: 236, width: 0, height: 34 }, svg);
      const rowText = txt(svg, X0 + 8, 258, `row ${mm(nominalRow)}`, "");

      const [bigNumber, bigCaption] = big.children;
      const setBig = (worst) => {
        bigNumber.textContent = worst ? mm(worstRow) : mm(nominalRow);
        bigNumber.className = `big-number ${worst ? "warn" : ""}`;
        bigCaption.textContent = worst
          ? `worst case, in a bay that may be ${mm(bayMin)}`
          : `at nominal, in a ${mm(bay.value)} bay`;
      };
      setBig(false);

      const panelsGrown = nominalRow + 3 * (panel.interval[1] - panel.value);
      const proxy = { v: nominalRow };
      const grow = () => {
        row.setAttribute("width", Math.max(0, zx(proxy.v) - X0));
        rowText.textContent = `row ${mm(proxy.v)}`;
        const past = Math.max(0, zx(proxy.v) - zx(bayMin));
        over.setAttribute("width", past);
      };
      tl.set([bayLow, bayLowText], { opacity: 0 });
      out.style.opacity = 0;
      step(0);
      tl.to(proxy, { v: nominalRow, duration: 0.8, onUpdate: grow });
      step(1);
      tl.to(proxy, { v: panelsGrown, duration: 1, onUpdate: grow });
      step(2);
      tl.to(proxy, { v: worstRow, duration: 0.9, onUpdate: grow, onComplete: () => setBig(true) });
      step(3);
      tl.to([bayLow, bayLowText], { opacity: 1, duration: 0.4 });
      tl.to(out, { opacity: 1, duration: 0.4 });

      toggle.addEventListener("click", () => {
        const worst = toggle.getAttribute("aria-pressed") !== "true";
        toggle.setAttribute("aria-pressed", String(worst));
        tl.pause();
        proxy.v = worst ? worstRow : nominalRow;
        grow();
        setBig(worst);
        gsap.set([bayLow, bayLowText], { opacity: worst ? 1 : 0 });
      });
    },
  });
}

// ─── Scenario 7: installation order (preview) ───────────────────────────────

function orderScenario() {
  const file = "err/install_order.fcd";
  const reorder = html("button", "button small", "Reorder the steps");
  reorder.type = "button";
  return scenario({
    id: "order",
    number: "07 · Construction order",
    preview: true,
    title: "Glazing goes on a frame that is there.",
    lead: "A construction plan is a list of steps. The checker follows the steps in order and refuses to install a part on another that is not installed yet.",
    file,
    extra: reorder,
    steps: [
      { text: "The plan installs the glazing on the frame first.", rule: "plan facade { install glazing on frame; install frame; }" },
      { text: "The frame is not there yet: the attachment breaks. E0301.", rule: "K10: install A on B needs B installed\nby an earlier step of the same plan." },
      { text: "Reordered: frame first, then the glazing. Accepted.", rule: "Each step only relies on installed parts: accepted." },
    ],
    async build({ svg, out, tl, step }) {
      const source = await example(file);
      const fixed = source.replace(/(\s*install glazing on frame;)(\s*install frame;)/, "$2$1");
      const wrongResult = analyse(source);
      const rightResult = analyse(fixed);
      showOutput(out, wrongResult);

      // The timeline of steps.
      txt(svg, 40, 40, "PLAN", "t-small", { "letter-spacing": "0.12em" });
      const stepBox = (y, label) => {
        const g = el("g", { transform: `translate(40,${y})` }, svg);
        el("rect", { class: "box ink", width: 250, height: 40, rx: 8 }, g);
        txt(g, 16, 25, label, "");
        return g;
      };
      const s1 = stepBox(60, "1  install glazing on frame");
      const s2 = stepBox(116, "2  install frame");

      // The elevation: a frame and its glazing.
      const fx = 400;
      const frameGhost = el("rect", { x: fx, y: 70, width: 200, height: 260, rx: 4, fill: "none", stroke: "var(--line)", "stroke-dasharray": "6 5" }, svg);
      const frame = el("rect", { x: fx, y: 70, width: 200, height: 260, rx: 4, fill: "none", stroke: "var(--ink)", "stroke-width": 10 }, svg);
      const glass = el("rect", { x: fx + 14, y: 84, width: 172, height: 232, fill: "rgba(120,160,210,0.25)", stroke: "var(--ink-2)" }, svg);
      const link = el("line", { x1: 290, y1: 80, x2: fx, y2: 200, class: "wire bad", "stroke-dasharray": "5 4" }, svg);
      const broken = txt(svg, (290 + fx) / 2 + 6, 168, "✗ frame not installed", "t-small t-bad", { "text-anchor": "middle" });
      txt(svg, fx + 100, 356, "frame", "t-small", { "text-anchor": "middle" });

      // On replay, start again from the wrong order.
      tl.call(() => {
        if (fixedShown) show(false);
        out.style.opacity = 0;
      });
      tl.set([frame, glass, link, broken], { opacity: 0 });
      out.style.opacity = 0;
      step(0);
      tl.to(s1, { x: 8, duration: 0.3, yoyo: true, repeat: 1 });
      tl.to(glass, { opacity: 0.9, y: -30, duration: 0.6 });
      step(1);
      tl.to(link, { opacity: 1, duration: 0.3 });
      tl.to(broken, { opacity: 1, duration: 0.3 });
      tl.to(glass, { y: 40, opacity: 0.3, duration: 0.6, ease: "power2.in" });
      tl.to(out, { opacity: 1, duration: 0.4 });
      let fixedShown = false;
      const show = (fixed) => {
        fixedShown = fixed;
        const r = fixedShown ? rightResult : wrongResult;
        showOutput(out, r);
        out.style.opacity = 1;
        s1.querySelector("text").textContent = fixedShown ? "1  install frame" : "1  install glazing on frame";
        s2.querySelector("text").textContent = fixedShown ? "2  install glazing on frame" : "2  install frame";
        reorder.textContent = fixedShown ? "Back to the wrong order" : "Reorder the steps";
        gsap.set([link, broken], { opacity: fixedShown ? 0 : 1 });
        if (fixedShown) {
          gsap.timeline()
            .set(glass, { opacity: 0, y: -30 })
            .to(frame, { opacity: 1, duration: 0.5 })
            .to(glass, { opacity: 0.9, y: 0, duration: 0.6 });
        } else {
          gsap.set(frame, { opacity: 0 });
          gsap.set(glass, { opacity: 0.3, y: 40 });
        }
      };
      reorder.addEventListener("click", () => show(!fixedShown));
      step(2);
      tl.to({}, { duration: 0.6 });
      tl.call(() => show(true));
      tl.to({}, { duration: 1.2 });
      void frameGhost;
    },
  });
}

// ─── Hero, problem and idea ─────────────────────────────────────────────────

async function hero() {
  const panelSvg = document.getElementById("hero-panel");
  const treeSvg = document.getElementById("hero-tree");
  const result = analyse(await example("ok/fig5_panel.fcd"));
  const tree = analyse("kind GlassThickness : Thickness");
  const value = (n) => binding(result, n);

  // An isometric façade panel: a thin slab, its frame, and its dimensions.
  const iso = (x, y, z) => [260 + (x - z) * 0.87, 250 + (x + z) * 0.5 - y];
  const poly = (points, attrs) => el("polygon", { points: points.map((p) => iso(...p).join(",")).join(" "), ...attrs }, panelSvg);
  const W = 190, H = 210, T = 26;
  const back = poly([[0, 0, 0], [W, 0, 0], [W, H, 0], [0, H, 0]], { fill: "#e9e3d6", stroke: "var(--ink-2)", "stroke-width": 1 });
  const side = poly([[W, 0, 0], [W, 0, T], [W, H, T], [W, H, 0]], { fill: "#ddd5c4", stroke: "var(--ink-2)", "stroke-width": 1 });
  const top = poly([[0, H, 0], [W, H, 0], [W, H, T], [0, H, T]], { fill: "#f2ede3", stroke: "var(--ink-2)", "stroke-width": 1 });
  const front = poly([[0, 0, T], [W, 0, T], [W, H, T], [0, H, T]], { fill: "#f4f0e7", stroke: "var(--ink)", "stroke-width": 1.25 });
  const glassPane = poly([[16, 16, T], [W - 16, 16, T], [W - 16, H - 16, T], [16, H - 16, T]], { fill: "rgba(120,160,210,0.18)", stroke: "var(--ink-2)", "stroke-width": 1 });

  // Leaders to the dimensions, with their kind (from the checker).
  const tag = (from, to, b) => {
    const [x1, y1] = iso(...from);
    const [x2, y2] = to;
    const line = el("line", { x1, y1, x2, y2, stroke: "var(--kind)", "stroke-width": 1 }, panelSvg);
    const isKind = b.type !== "Length";
    const g = pill(panelSvg, `${b.name} : ${b.type} = ${b.value} m`, isKind ? "token" : "token plain", 12);
    g.setAttribute("transform", `translate(${x2},${y2})`);
    return [line, g];
  };
  const tags = [
    ...tag([W, H, T / 2], [360, 30], value("thickness")),
    ...tag([0, H / 2, T], [120, 300], value("inset")),
    ...tag([W, 0, T], [380, 360], value("offset")),
  ];

  // The kind tree, the signature motif.
  const box = treeSvg.getBoundingClientRect();
  treeSvg.setAttribute("viewBox", `0 0 ${Math.max(box.width, 300)} 150`);
  const t = drawTree(treeSvg, parentMap(tree), ["GlassThickness", "Inset"], { x: 0, y: 20, width: Math.max(box.width, 300), step: 54 });

  if (!gsap || REDUCE) return;
  const edges = [...t.edges.values()].map(drawable);
  gsap.timeline({ delay: 0.2 })
    .from([back, side, top], { opacity: 0, y: 20, duration: 0.7, stagger: 0.12, ease: "power2.out" })
    .from(front, { opacity: 0, y: 30, duration: 0.7, ease: "power2.out" }, "-=0.3")
    .from(glassPane, { opacity: 0, duration: 0.6 })
    .from(tags, { opacity: 0, duration: 0.4, stagger: 0.08 })
    .from([...t.groups.values()], { opacity: 0, scale: 0.6, transformOrigin: "50% 50%", duration: 0.35, stagger: 0.1 }, 0.4)
    .to(edges, { strokeDashoffset: 0, duration: 0.6, stagger: 0.1 }, 0.6);
}

function problem() {
  const svg = document.getElementById("problem-stage");
  // Three unnamed sliders, wired to a panel node. The values are those of
  // the paper's Fig. 5; here they are numbers without names, on purpose.
  const sliders = [-1.0, 0.0, 0.9];
  const ports = ["inset", "offset", "thickness"];
  const sy = [90, 180, 270];
  sliders.forEach((v, i) => {
    el("rect", { x: 30, y: sy[i] - 20, width: 150, height: 40, rx: 8, class: "box ink" }, svg);
    el("line", { x1: 46, x2: 140, y1: sy[i], y2: sy[i], class: "tick" }, svg);
    el("circle", { cx: 46 + ((v + 1) / 2) * 94, cy: sy[i], r: 6, fill: "var(--ink)" }, svg);
    txt(svg, 160, sy[i] + 4, `${v}`, "", { "text-anchor": "middle" });
  });
  el("rect", { x: 300, y: 60, width: 130, height: 240, rx: 10, class: "box ink" }, svg);
  txt(svg, 365, 50, "panel", "t-small", { "text-anchor": "middle" });
  ports.forEach((p, i) => txt(svg, 312, sy[i] + 4, p, "t-small"));
  const wire = (from, to) => el("path", { class: "wire", d: `M180,${sy[from]} C240,${sy[from]} 240,${sy[to]} 300,${sy[to]}` }, svg);
  const wires = [wire(0, 0), wire(1, 1), wire(2, 2)];

  // The panel's section: base, offset and thickness, to scale (1 m = 70 px).
  const base = 520;
  txt(svg, base + 40, 50, "section", "t-small", { "text-anchor": "middle" });
  el("line", { x1: base, x2: base, y1: 70, y2: 330, class: "bayline" }, svg);
  const slab = el("rect", { x: base, y: 80, width: 0.9 * 70, height: 240, class: "part" }, svg);
  const note = txt(svg, base + 30, 352, "", "t-small t-bad", { "text-anchor": "end" });
  const quiet = txt(svg, 365, 340, "", "t-small", { "text-anchor": "middle" });

  if (!gsap) return;
  const tl = gsap.timeline({ paused: true });
  tl.to({}, { duration: 0.6 })
    .to(wires[0], { attr: { d: `M180,${sy[0]} C240,${sy[0]} 240,${sy[2]} 300,${sy[2]}` }, duration: 0.8, ease: "power2.inOut" })
    .to(wires[2], { attr: { d: `M180,${sy[2]} C240,${sy[2]} 240,${sy[0]} 300,${sy[0]}` }, duration: 0.8, ease: "power2.inOut" }, "<")
    .call(() => wires.forEach((w, i) => i !== 1 && w.classList.add("bad")))
    .to(slab, { attr: { x: base - 70, width: 70 }, duration: 0.8, ease: "power2.inOut" })
    .call(() => {
      slab.style.fill = "var(--error-soft)";
      slab.style.stroke = "var(--error)";
      note.textContent = "thickness = −1.0 m: built anyway";
      quiet.textContent = "no warning";
    });
  if (REDUCE) tl.progress(1);
  else if (ScrollTrigger && !PRESENT) ScrollTrigger.create({ trigger: svg, start: "top 65%", once: true, onEnter: () => tl.play() });
  document.querySelector('[data-replay="problem"]').addEventListener("click", () => {
    wires.forEach((w) => w.classList.remove("bad"));
    slab.style.fill = "";
    slab.style.stroke = "";
    note.textContent = "";
    quiet.textContent = "";
    tl.restart();
  });
  PLAYERS.set(document.getElementById("problem"), () => document.querySelector('[data-replay="problem"]').click());
}

async function idea() {
  const source = await example("err/fig5_swap.fcd");
  const result = analyse(source);
  // The program without its comment header, with the bug highlighted.
  const code = source
    .split("\n")
    .filter((l) => !l.startsWith("--"))
    .join("\n")
    .trim();
  const pre = document.getElementById("idea-code");
  pre.replaceChildren();
  for (const line of code.split("\n")) {
    const m = line.match(/^(.*thicken\(mid, )(inset)(\).*)$/);
    if (m) {
      pre.append(m[1]);
      pre.append(html("span", "hl", m[2]));
      pre.append(m[3] + "\n");
    } else {
      pre.append(line + "\n");
    }
  }
  showOutput(document.getElementById("idea-output"), result);
}

/// Rigour cards, the workflow chain and the PhD columns fill in one after
/// the other when they come into view.
function reveal() {
  if (!gsap || REDUCE) return;
  for (const [id, items] of [
    ["rigour-cards", ".card"],
    ["workflow-chain", "li"],
    ["phd-columns", "article"],
  ]) {
    const box = document.getElementById(id);
    const targets = box.querySelectorAll(items);
    const tl = gsap.timeline({ paused: true }).from(targets, { opacity: 0, y: 24, duration: 0.5, stagger: 0.18, ease: "power2.out" });
    PLAYERS.set(box.closest("[data-scene]"), () => tl.restart());
    if (PRESENT) continue;
    if (ScrollTrigger) ScrollTrigger.create({ trigger: box, start: "top 75%", once: true, onEnter: () => tl.play() });
    else tl.progress(1);
  }
}

// ─── Presentation mode ──────────────────────────────────────────────────────

function presentation() {
  document.body.classList.add("present");
  const scenes = [...document.querySelectorAll("[data-scene], .scenes-intro")]
    .filter((s) => s.offsetParent !== null)
    .sort((a, b) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1));
  let index = 0;
  const counter = document.getElementById("present-count");
  const go = (i) => {
    index = Math.max(0, Math.min(scenes.length - 1, i));
    scenes[index].scrollIntoView({ behavior: REDUCE ? "auto" : "smooth" });
    counter.textContent = `${index + 1} / ${scenes.length}`;
    const play = PLAYERS.get(scenes[index]);
    if (play && !REDUCE) setTimeout(play, 450);
  };
  window.addEventListener("keydown", (e) => {
    if (["ArrowRight", "ArrowDown", "PageDown", " "].includes(e.key)) {
      e.preventDefault();
      go(index + 1);
    } else if (["ArrowLeft", "ArrowUp", "PageUp"].includes(e.key)) {
      e.preventDefault();
      go(index - 1);
    } else if (e.key === "Escape") {
      location.search = "";
    }
  });
  go(0);
}

// ─── Start ──────────────────────────────────────────────────────────────────

async function main() {
  const bar = document.querySelector(".topbar");
  window.addEventListener("scroll", () => bar.classList.toggle("scrolled", window.scrollY > 10), { passive: true });

  await ready;
  const list = document.getElementById("scenario-list");
  const scenarios = [swapScenario(), subtypingScenario(), launderingScenario(), torqueScenario(), ruleScenario(), stackScenario(), orderScenario()];
  for (const s of scenarios) list.append(s.section);

  problem();
  reveal();
  await Promise.all([hero(), idea(), ...scenarios.map((s) => s.run())]);
  if (ScrollTrigger) ScrollTrigger.refresh();
  if (PRESENT) presentation();
  document.documentElement.dataset.ready = "true";
}

main().catch((err) => {
  console.error(err);
  document.documentElement.dataset.ready = "error";
});
