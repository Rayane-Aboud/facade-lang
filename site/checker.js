// The checker, compiled to WebAssembly, loaded once for the whole page.
// The story (story.js) and the playground (app.js) share this instance.

import init, { check, prelude } from "./pkg/facadelang.js";

export const ready = init();

/// Check a program; returns the parsed JSON analysis.
export function analyse(source) {
  return JSON.parse(check(source));
}

export { check, prelude };
