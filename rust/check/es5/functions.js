/** @fileoverview Arrow functions, parameters, patterns, templates, loops. */
goog.provide('t.functions');

const a1 = (x) => x + 1;
const a2 = () => this;
function outer(p) {
  const f = () => { return () => [this, arguments, p]; };
  function inner() { return () => this.x; }
  return [f, inner];
}
function defaults(a = 1, b, {c, d = 2, 'e': e, ['f' + 1]: g} = {}, [h, , i = 3, ...j] = [], k = undefined, l = void 0) {
  function first() {}
  return [a, b, c, d, e, g, h, i, j, k, l, first];
}
function rest(a, ...b) { return b.length; }
function rest0(...b) {}
function restPattern(a, ...[b, c]) { return b + c; }
function patterns(o, list) {
  const {x, y: {z}} = o;
  let [p, q] = list;
  var {v = 3} = o;
  let w;
  ({w} = o);
  [p, q] = [q, p];
  const r = ([p, q] = list);
  try { w(); } catch ({message}) { v = message; }
  try { w(); } catch { v = 1; }
  for (const {length} in o) { v += length; }
  return [x, z, p, q, v, w, r];
}
function templates(a, tag) {
  return [``, `a`, `a${a}`, `${a}`, `${a}b${a}c`, `${a}${a}`, tag`x${a}y`, tag`\n${a}`, tag.f`q`];
}
function objects(k, q) {
  const o = {m() { return 1; }, k, [k]: 1, 'quoted': 2, plain: 3, ['x' + k]() {}, get g() { return 1; }};
  while ({[k]: 1}[q]) { q++; }
  return o;
}
function loops(list) {
  const fs = [];
  for (let i = 0; i < 3; i++) { fs.push(() => i); }
  for (let i = 0; i < 3; i++) { let j = i, k; const m = 2; fs.push(() => j + k + m); j++; }
  for (const k in list) { fs.push(function() { return k; }); }
  for (var v in list) { const y = v; fs.push({get y() { return y + this.q; }}); }
  let n = 0;
  do { let y = n; fs.push(() => y); n++; } while (n < 3);
  lab: while (n < 9) { n++; let q; const s = n; if (n == 4) continue lab; fs.push(() => () => q + s + n); }
  for (let a = 0; a < 2; a++) for (let b = 0; b < 2; b++) { fs.push(() => a + b); }
  for (;;) { const z = 1; fs.push(() => z); if (n) break; }
  for (let i = 0, e = 2; i < e; i++) { let used; used = i; fs.push(used); }
  return fs;
}
function blocks(x) {
  if (x) { function g() { return 1; } function h() { return g(); } h(); }
  { let x = 2; blocks(x); }
  { const x = 3; blocks(x); }
  let u;
  return u;
}
function nt() { return (() => ({a: this, b: arguments[0]}))(); }
t.functions.all = [a1, a2, outer, defaults, rest, rest0, restPattern, patterns, templates, objects, loops, blocks, nt];
