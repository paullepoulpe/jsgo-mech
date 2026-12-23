/** @fileoverview InlineVariables. */
function u(var_args) { window.console.log(arguments); }
/** @const */ var K = 5; var K2 = -7; var never; var fnOnce = function(q) { return q + K; }; var twoStep; twoStep = window.a;
var str = 'abc'; var al1 = str; var al2 = al1; var ext = window; var extAl = ext;
u(K, K2, never, never, fnOnce(1), twoStep, al2, extAl, extAl);
function a1(x, y) { var c = x; var d = y; y = 3; u(c, c, d); }
function a2(x) { arguments[0] = 1; var c = x; u(c, c); }
function a3(x) { var c = x; u(c, arguments.length, arguments[0], c); }
function a4(x) { var c = x; u.apply(null, arguments); u(c, c); }
function a5(x) { var c = x; u(arguments); u(c, c); }
function a6() { var that = this; u(that.x, that.y); }
function a7() { var that = this; return function() { return that.x + that.y; }; }
function a8() { var that = this; return function() { return that.x; }; }
function a9(o) { var x = o.a; u(1); return x; }
function b1(o) { var x = o.a; return x + o.b; }
function b2(o) { var x = o.f(); var y = o.b; return x + y; }
function b3(o) { var x = o.f(); return 1 + x; }
function b4(o) { var x = o.f(); if (o.z) { return x; } }
function b5(o) { var x; x = o.f(); return x; }
function b6(o) { var x; x = 5; return x + x; }
function b7(o) { var x; if (o) { x = 5; } return x; }
function b8(o) { var x = o.method; return x(1); }
function b9(o) { var x = function() { return 1; }; o.z(); return x(); }
function c1(o) { for (var i = 0, j = o; i < 3; i++) { var k = i; u(k, j); } }
function c2(o) { for (var i in o) { var k = i; u(k); } }
function c3(o) { try { u(1); } catch (e) { var k = e; u(k); u(function() { var z = e; u(z, z); }); } }
function c4(o) { var f = inner; function inner() { return 1; } return f() + 2; }
function c5(o) { return once(); function once() { return o; } }
function c6(o) { function once2() { return o; } return once2(); }
function c7(o) { lab: var q = o; return q; }
function c8(o) { var a = o, b = a, c = b; u(c, a); }
function c9(o) { var a = undefined; var b = NaN; var c = void 0; u(a, b, c, a); }
function d1(o) { var never2; u(never2, never2); var e1; if (o) { u(e1); } }
function d2(o) { var a = [1, {b: 2}]; o.y(); u(a); }
function d3(o) { var a = o + 1; { u(a); } }
function d4(o) { var a = o.x; o.x = 3; return a; }
function d5(o) { var a = o; o = 3; return a; }
function d6(o) { var a = arguments; return a[0] + a[1]; }
function d7(o) { /** @noinline */ var a = 5; return a + a; }
function d8(o) { var t = o; while (t) { t = t.next; } var w = 5; w++; u(w); }
function d9(o) { var s = o.a ? 1 : 2; o.f(s); var z = o.g(); var y = o.h(); u(z, y); }
function e1(o) { switch (o) { case 1: var sw = 4; u(sw); break; default: var sx = o; u(sx); } }
function e2(o) { var x = o.a; do { var l = x; u(l); } while (o.b()); }
var _exported = 5; u(_exported);
var g1 = function() { return h1(); }; function h1() { return g1; }
var g2 = {a: 1}; u(g2); var g3 = u; g3(1); g3(2);
var g4 = /** @type {?} */ (window.g).x; u(/** @type {string} */ (g4));
var num = /** @type {number} */ (window.foo); u(/** @type {string} */ (/** @type {*} */ (num)), num);
function f1(o) { var p1 = o; return function() { var p2 = p1; return function() { var p3 = p2; return p3 + p2; }; }; }
u(a1, a2, a3, a4, a5, a6, a7, a8, a9, b1, b2, b3, b4, b5, b6, b7, b8, b9, c1, c2, c3, c4, c5, c6, c7, c8, c9, d1, d2, d3, d4, d5, d6, d7, d8, d9, e1, e2, g1, f1);
