/** @fileoverview Calls that get the body of a function. @suppress {checkTypes,suspiciousCode,uselessCode,undefinedVars,missingProperties,checkVars} */

/** @type {!Array<*>} */
window['fiOut'] = [];
/** @param {...*} v */
window['fiUse'] = function(v) { window['fiOut'].push(v); };

// Direct.
/** @noinline */ function fiEffect(a) { window['fiUse'](a); return a; }
function fiAdd(a, b) { return a + b; }
function fiTwice(a) { return a * a; }
function fiNothing(a, b) {}
function fiConstant() { return 7; }
window['fiUse'](fiAdd(1, 2), fiAdd(window['x'], fiEffect(3)), fiAdd(fiEffect(4), fiEffect(5)));
window['fiUse'](fiTwice(6), fiTwice(window['y']), fiTwice(fiEffect(7)), fiTwice('ab'), fiTwice('a'));
window['fiUse'](fiNothing(), fiNothing(fiEffect(1), 2), fiNothing(1, 2, fiEffect(3)), fiConstant(), fiConstant(fiEffect(9)));
fiNothing(fiEffect(8));

// Blocks with returns, names and labels.
function fiFind(list, what) {
  var i = 0, found = -1;
  outer: for (; i < list.length; i++) {
    for (var j = 0; j < 3; j++) {
      if (list[i] == what + j) { found = i; break outer; }
      if (list[i] == null) continue outer;
    }
    if (found > 100) return null;
  }
  if (found < 0) { return; }
  try { window['fiUse'](found); } catch (e) { window['fiUse'](e); return e; }
  return found;
}
window['fiFind'] = function(l) {
  var r = fiFind(l, 4);
  window['fiUse'](r);
  var t = 1;
  t = fiFind(l, 5);
  while (t < 9) {
    var again = fiFind(l, t);
    t += again;
    if (l && fiFind(l, 6)) return t;
  }
  fiFind(l, 7);
  return t ? fiFind(l, 8) : fiFind(l, 9) + 1;
};

// Values in loops.
function fiLoop(n) {
  var sum;
  var other = n;
  if (n > 3) sum = 1;
  for (var k = 0; k < 3; k++) { var last; if (k == 1) last = k; window['fiUse'](last); }
  window['fiUse'](sum, other);
}
window['fiLoop'] = function() {
  for (var q = 0; q < 5; q++) { fiLoop(q); }
  do { fiLoop(q); q--; } while (q > 0);
};

// Arguments that need variables.
function fiOrder(a, b, c) { window['fiUse'](b); a = a + 1; return a + b + c.x + c.y; }
window['fiOrder'] = function(o, p) {
  var z = fiOrder(o.a, o.b, p);
  z += fiOrder(o.f(), p.g(), {x: 1, y: [2]}) * 2;
  return z + fiOrder(p, o, window['z']) + fiOrder(1, 2, p, o.h(), o.i());
};
function fiFirst(a) { return a.x + window['fiUse'](a.y); }
function fiLater(a, b) { return window['fiUse'](1) + a + b; }
window['fiFirst'] = function(o) { return fiFirst(o) + fiFirst(o.k) + fiLater(o.x, 5) + fiLater(o, o.m()); };

// `this`.
/** @this {?} */
function fiThis(a) { this.fiField = a; return this.fiField + this.fiOther; }
/** @this {?} */
function fiThisLong(a) { if (a) return this.fiField; this.fiField = a; window['fiUse'](this); }
window['fiThis'] = function(o) {
  fiThis.call(o, 1);
  fiThis.call(this, 2);
  fiThis.call(o.p(), 3);
  var r = fiThisLong.call(o.p(), 4);
  r = fiThisLong.call(this, 5) + fiThisLong.call(o, 6);
  fiTwice.call(o.r(), 5);
  return r + fiThis.call(o.q, fiEffect(2));
};

// Order of the parts of an expression.
function fiBig(a) { if (a.length) { window['fiUse'](a); return a[0]; } return a; }
window['fiParts'] = function(o, u, v) {
  o.x[u.y()] = fiBig(v);
  o.z = u.w + fiBig(o) + v.t;
  u.m(fiBig(o), v.n(fiBig(u)));
  o.x.y(u.z(), fiBig(v));
  o['a' + u].b(fiBig(v));
  o[u.k] += fiBig(v);
  o.c += o.d() + fiBig(v);
  var a1 = o && u.f() && fiBig(v) || fiBig(u);
  var b1 = [o.a(), fiBig(u), {c: fiBig(v), d: u.e()}], c1 = u ? v.s : fiBig(v);
  if (fiBig(o) && fiBig(u)) { o = fiBig(v) || 3; } else if (!fiBig(v)) return fiBig(u) + a1;
  switch (fiBig(b1)) { case 1: return c1; default: throw fiBig(c1); }
};
window['fiParts2'] = function(o, u) {
  for (var i = fiBig(o); i < fiBig(u); i += fiBig(o)) window['fiUse'](i);
  for (var k in fiBig(o)) { window['fiUse'](k, fiBig(u)); }
  l: { m: { if (fiBig(o)) break l; fiBig(u); break m; } }
  return (fiBig(u), o) + new o.C(u.a(), fiBig(o)) + (u.a, u.b)(fiBig(u)) + -fiBig(o) + typeof fiBig(u);
};

// Functions that are called where they are.
(function(a, b) { var t = a; window['fiUse'](t + b); })(1, window['w']);
window['fiUse']((function() { return window['v']; })());
(function() { this.fiInCall = 5; }).call(window);
(function() { window['fiClosure'] = function(x) { return x + window['s']; }; })();
(function() { (function(y) { window['fiUse'](y); fiBig(y); })(fiBig(window)); fiTwice(window['r']); })();
window['fiNested'] = function(o) {
  return (function(a) { if (a) return a; window['fiUse'](a); return (function(c) { return c * 2; })(a + 3); })(o.b) +
      (function() { return function(d) { return d; }; })()(3);
};

// Functions in functions, and ones that only one place uses.
function fiMaker(x) { return function(y) { return x + y; }; }
function fiMaker0() { return function(y) { return y + window['q']; }; }
window['fiMaker'] = fiMaker(5);
window['fiMaker1'] = fiMaker0();
window['fiMaker2'] = fiMaker0();
if (window['p']) { window['fiMaker3'] = fiMaker0(); }
function fiOnce(a) { var n = a.length; while (n--) { if (a[n] === 3) return n; } return fiOnce2(a) + 1; }
function fiOnce2(a) { var m = 0; for (var i2 = 0; i2 < a.length; i2++) m += a[i2]; window['fiUse'](m, a); return m; }
window['fiOnce'] = function(o) { return fiOnce(o); };
function fiChainA(a) { window['fiUse']('a', a); fiChainB(a); fiChainB(a + 1); }
function fiChainB(b) { window['fiUse']('b', b); fiChainC(b); }
function fiChainC(c) { window['fiUse']('c', c); if (c) { window['fiUse'](c); } }
window['fiChain'] = function(o) { fiChainA(o); fiChainC(o.x); };

// Ones that stay.
function fiRecursive(n) { return n ? fiRecursive(n - 1) : 0; }
function fiArguments() { return arguments.length; }
var fiSet = function() { return 1; };
if (window['o']) fiSet = function() { return 2; };
function fiPassed(a) { return a + 1; }
/** @noinline */ function fiStays(a) { return a; }
/** @encourageInlining */ function fiWanted(a) { window['fiUse'](a, a, a); window['fiUse'](a + 1, a + 2, a + 3); return a ? a + 5 : [a, a, a]; }
window['fiStay'] = [fiRecursive(3), fiArguments(1, 2), fiSet(), fiPassed(4), fiPassed, fiStays(5), fiPassed.apply(null, [1])];
window['fiWanted'] = function(a, b) { return [fiWanted(a), fiWanted(b), fiWanted(a + b)]; };
window['fiInner'] = function(o) {
  var self = this;
  function inner1(a) { return self.x + a; }
  var inner2 = function(a) { window['fiUse'](a); o = a; return a; };
  /** @const */ var fixed = inner2(o.x);
  o.each(function(e) { return inner1(e) + inner2(e) + fixed; });
  for (var i3 = 0; i3 < 3; i3++) { /** @const */ var each = inner2(i3) + fixed; window['fiUse'](each, each); }
  return inner1(o);
};
/** @constructor */
function FiClass(a) { this.fiA = a; }
FiClass.prototype.fiGet = function(i) { window['fiUse'](i); return this.fiA[i]; };
FiClass.prototype.fiBoth = function(i, j) { return this.fiGet(i) + this.fiGet(j); };
window['fiClass'] = function(a) { var c = new FiClass(a); return c.fiBoth(1, 2) + new FiClass(a).fiGet(3); };
