/** @fileoverview Newer operators, spread, loops. */
goog.provide('t.operators');

function chains(a, b) {
  const x = a?.b;
  const y = a?.b.c?.[b].d;
  a.b?.(1);
  a?.b(1)?.(2).c(3);
  (a?.b)(3);
  (a?.b).c;
  delete a?.b;
  delete a?.b?.c;
  if (a.b.c?.d) return x;
  lab: while (a?.b) { b(); }
  return a ? y : a?.[b](1);
}
function nullish(a, b) { let c = a ?? b; if (a.x ?? (b ?? c)) return c; return a() ?? 1; }
function objectSpread(a, b) { return [{...a}, {x: 1, ...a, y: 2, z() {}, ...b(), w: 3}, {...a, ...b}]; }
/** @param {number} a */
function exponent(a, b) { a **= 2; b.c **= 3; b[a()] **= 4; b().c **= a ** 2; return a ** b ** 2; }
function spread(a, b, ...c) {
  return [[...a], [1, ...a, 2, ...[3, 4]], [...a, ...b], a(...b), a.b(...c), a.b.c(1, ...b), a().b(...b, 2), new a(...b),
    new a.b(1, ...b, 2), a(...arguments), a.b(...arguments), a(...[1, 2]), Math.max(...a), (0, a.b)(...b), new a(...[1]), /** @type {?} */ (a)(...b)];
}
function forOf(a, b) {
  for (const x of a) { b(x); }
  for (let y of a) { b(() => y); }
  for (var z of a) { b(z); }
  for (z of a) { b(z); }
  for (b.c of a) { b(z); }
  for (b[1] of a) for (const {q, r} of a) { b(q, r); }
  out: for (const [k, v] of a) { if (k) continue out; if (v) break out; }
}
t.operators.all = [chains, nullish, objectSpread, exponent, spread, forOf];
