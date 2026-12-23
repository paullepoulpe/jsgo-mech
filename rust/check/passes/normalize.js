/** @fileoverview Cases for Normalize and the passes around it. */
goog.provide('n.x');

/** @define {boolean} */
n.x.FLAG = goog.define('n.x.FLAG', false);
/** @define {string} */
n.x.TEXT = goog.define('n.x.TEXT', 'abc');
/** @define {number} */
n.x.COUNT = goog.define('n.x.COUNT', -3);

/**
 * @param {number} a
 * @param {!Array<number>} list
 * @return {number}
 */
n.x.loops = function(a, list) {
  var r = 0;
  for (var i = 0, j = 10; i < j; i++) r += i;
  out: for (var k = 0; k < 3; k++) {
    inner: for (i = 1; i < 2; i++) {
      if (i == a) continue out;
      r -= k;
    }
  }
  for (var key in list) r += Number(key);
  for (var v of list) r += v;
  for (const v of list) r += v;
  for (let v = 0, w = 1; v < w; v++) r *= v;
  while (r > 1000) r /= 2;
  block: { if (a) break block; r++; }
  single: if (a) { break single; }
  do { r **= 2; } while (r < 3);
  for (;;) break;
  for (var {length} of [[1], [2]]) r += length;
  return r + helper(a);
  function helper(b) { return b; }
  var after = 1;
  function helper2() { return after; }
};

/** @param {{a: number, b: !Array<number>}} o @return {number} */
n.x.patterns = function(o) {
  var {a, b: [c, d = 3]} = o, e = 1;
  const {b: [, f]} = o;
  var a = a + 1;
  /** @const */ var g = 5;
  var h;
  var h;
  return a + c + d + e + f + g;
};

/** @param {number} a @param {number} b */
n.x.names = function(a, b) {
  var a = b;
  var b;
  { let a = 1; { let a = 2; b = a; } const CONST_A = a; b = CONST_A; }
  var f = function a(b) { return b ? a(b - 1) : 0; };
  var g = (a) => a + b, h = a => { return a; };
  try { f(1); } catch (a) { var c = a; }
  try { f(1); } catch (a) { }
  class K { m(a) { return a; } }
  const L = class K { static n() { return K; } };
  switch (a) { case 1: let z = 1; b = z; break; default: b = 2; }
  return [f, g, h, c, K, L, arguments];
};

/** @return {function(): number} */
n.x.twice = function() { var q = 1; if (q) { let q$jscomp$1 = 3; { let q = q$jscomp$1; return () => q; } } return () => q; };

/** @record */
n.x.Rec = function() {};
/** @type {number|undefined} */
n.x.Rec.prototype.p;

/** @param {!n.x.Rec} o @param {!Object<string, number>} m @param {string} s */
n.x.logical = function(o, m, s) {
  let t = 0;
  t ||= 1;
  t &&= 2;
  o.p ??= 5;
  m[s + 'x'] ||= 7;
  if (o.p) o.p &&= (t ||= 3);
  l: t ??= 5;
  const f = () => o.p ||= 4;
  return f;
};

/** @type {number} */
var dup = 1;
/** @suppress {duplicate} */ var dup = 2;
function dup2() { return 1; }
let first = 1, second = 2, third = first;
goog.exportSymbol('n.x', n.x);
goog.exportSymbol('n.y', [n.x.FLAG, n.x.TEXT, n.x.COUNT, dup, dup2, first, second, third, goog.getCssName('a-b'), goog.getCssName(n.x.TEXT, 'c')]);
