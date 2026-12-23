/** @fileoverview RemoveUnusedCode. */
goog.provide('test.unused');

/** @noinline */ function run(x) { window['f'] = x; return x; }

// Variables.
var u1; var u2 = 1; var u3 = run(1); var u4 = function() { return u5; }; var u5 = 5; var u6 = u6a, u6a = u7; var u7 = run;
function uf1() { uf2(); } function uf2() { uf1(); }
var r1 = 1; run(r1); r1 = 2;
var w1; w1 = 1; w1 = run(2); run(w1 = 3); var w2; w2 = w2 || {}; w2.a = 1; w2.b = run(3); w2['c'] = 1; w2[run(4)] = 5; w2[run(5)] = run(6);
var w3 = run({}); w3.a = 1; var w4 = {}; w4.a = 1; w4.b.c = 2; var w5 = {}; w5.prototype = {a: 1}; w5.prototype.b = 1;
var w6 = function() {}; w6.prototype = run(1); w6.a = 1; var w7 = 1; w7 += 1; w7++; var w8 = window; w8.zed = 1;
var w9 = {}; w9 instanceof run; run(1 instanceof w9); var wa = function() {}; run(run(2) instanceof wa); (function() {}) instanceof wa;
var wb = function named() { return 1; }; run(function named2() { return 1; }); run(function named3() { return named3; });
run(function() { var l1 = 1; var l2 = run(l1); function l3() {} return function l4() { l3(); }; });
for (var i1 = 0, i2 = 1; run(1); ) {} for (var i3 = 1; ; ) { break; } for (var i4 = run(1), i5; ; ) { break; } for (var i6 in window) {}
for (i1 = 0; run(1); i2++) { run(i1); }
try { run(1); } catch (e1) { }

// Classes.
/** @constructor */ function C1() { this.a = 1; this.b = 2; this.c = run(1); this.d; this.e++; --this.g; this.h += 1; this.k = this.l = 3; run(this.m = 2); }
C1.prototype.m1 = function() { return this.b; };
C1.prototype.m2 = function() { this.m2(); };
C1.prototype.m3 = function() {}; C1.prototype.m4; C1.prototype.m5 = run(9); C1.prototype.m6 = 1; C1.prototype.m6++; C1.prototype.toString = function() { return 'a'; };
C1.prototype['m7'] = 1; C1.prototype[run(1)] = 2; C1.st1 = 1; C1.st2 = function() {}; C1.st3 = 3; run(C1.st3); C1.prototype.m8 = C1.prototype.m9 = function() {};
run(new C1().m1()); run(C1.prototype.m8);
/** @constructor */ function C2() {} C2.prototype = {a1: 1, 'a2': 2, a3: function() { return this.a4; }, a4: run(1), get a5() { return 1; }, set a5(x) { run(x); }, a6: 1};
run(new C2().a3());
/** @constructor @extends {C1} */ function C3() { C1.call(this); } goog.inherits(C3, C1); C3.prototype.m1 = function() { return 7; };
/** @constructor @extends {C1} */ function C4() { C1.call(this); } goog.inherits(C4, C1); C4.prototype.m1 = function() { return 8; }; run(new C4);
/** @constructor */ function C5() {} goog.addSingletonGetter(C5); /** @constructor */ function C6() {} goog.addSingletonGetter(C6); run(C6.getInstance());
Object.defineProperties(C5.prototype, {p1: {get: function() { return 1; }}}); Object.defineProperties(C6.prototype, {p2: {value: 1}, p3: {value: run(1)}, 'p4': {value: 1}});
Object.defineProperties(C6, {p5: {set: function(x) { run(x); }}}); C6.p5 = 1; C6.p5++; run(Object.defineProperties(C6, {p6: {value: 1}}));
(run(1), C6).prototype.x1 = 1; run(C6).prototype.x2 = run(1); (function() {}).prototype.x3 = 1; run(1).prototype.x4++; run(1).prototype.x5; run(1).prototype.x6 = run(2);
var ns = {n1: 1, n2: function() {}, 'n3': 3}; run(ns); run(ns.n1); ns.n4 = 4; ns.n2.prototype.q = 1;
class E1 { constructor() { this.x7 = 1; } m1() { return 1; } static s1() {} get g1() { return 1; } set g1(x) {} }
class E2 extends E1 { m1() { return super.m1(); } static s1() { return 1; } get g2() { return 2; } }
run(new E2().m1()); run(E2.s1());
/** @interface */ function I1() {} I1.prototype.i1 = function() {}; /** @record */ function I2() {} /** @type {number} */ I2.prototype.i2;
/** @enum {number} */ var En = {A1: 1, B1: 2, C1: 3}; run(En.A1); /** @enum {string} */ var En2 = {A1: 'a'};
goog.weakUsage && goog.weakUsage(C3); run(goog.reflect.objectProperty('m6', C1));
goog.reflect = {}; goog.reflect.objectProperty = function(x, y) { return x; };

// Parameters.
run(function(a, b, c) { return a; }); run(function(a, b, c) { return c; }); run(function(a, b) { return arguments; }); run(function(a, b) { a = 1; b.x = 1; });
run(function(a) { function g(b, c) { return b; } return g(1); }); run({get h1() { return 1; }, set h1(x) {}});
run(function(a) { a = run(1); }); run(function(a) { var a; a = 1; }); run(function(a = 1, b = run(2), ...c) {}); run(([a, b], {c, d}) => a);

// Polyfills.
run(new Map); run([1].includes(1)); run(typeof Set); if (window.WeakMap) { run(new WeakMap); } run('a'.startsWith('b')); run([].flat && [].flat());
run(Array.from); Object.assign({}, {}); run(Promise.resolve(1)); run(Symbol && Symbol.iterator);

(function() {
  var self = this; var x1 = 1, x2 = run(1); this.q1 = x1; self.q2 = 2; run(this.q1); var x3 = {}; x3.y = x2; var x4 = [1]; x4[0] = 2; x4[run(1)]++;
  function inner(a, b) { return inner(b); }
  var x5 = x5 || {}; x5.a = 1; var x6 = x5; run(1), x6; var x7 = run(x7 = 1); x7 && (x7 = 2); x7 ? x7 = 1 : 2; run(1) && (x4 = 1), run(2);
  var x8; for (x8 in window) {} for (var x9 of [1, 2]) { run(1); } do { x8 = 1; } while (x8 = run(1)); switch (x3 = 1) { case 1: x4 = 2; }
  label: { x1 = 5; break label; } return;
}).call(window);
test.unused.a = 1; test.unused.b = function() {}; window['t'] = test.unused.b; test.unused.c = {d: 1}; test.unused.c.d = 2;
window.onload = function(e) { this.x = 1; }; window['z'].onclick = 1; document.title = 'a'; test.unused.c.innerHTML = 1;
