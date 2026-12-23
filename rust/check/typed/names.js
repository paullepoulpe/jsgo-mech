var a = 1, /** @type {string} */ b, /** @const */ c = 'x'; let d = null; const e = undefined, e2 = [1], e3 = /x/, e4 = {}, e5 = 1n, e6 = `t`, e7 = !a, e8 = -1, e9 = 'a' + 1;
/** @type {number} */ var a;
/** @type {string} */ var a;
/** @type {number} */ var f = 1, g = 2;
/** @const */ var ns = {}; /** @const */ ns.a = 1; ns.b = 'x'; /** @type {number} */ ns.c; ns.d; ns.e = {}; ns.e.f = function(a) {}; ns.g.h = 1; /** @const */ ns.i = ns.a; ns['q'] = 1;
/** @enum {string} */ var En = {A: 'a', B: 'b', 'C': 'c', 4: 'd'}; /** @enum */ ns.En = {X: 1}; /** @enum {number} */ var En2 = En; /** @enum {number} */ var En3 = 5; /** @enum {number} */ var En4;
/** @enum {string} */ var En5 = {['x']: 'a', Y: 'y', m() {}}; /** @const */ var En6 = En; const En7 = ns.En; /** @type {En6} */ var en6; /** @type {En7} */ var en7;
/** @typedef {string|number} */ var Td; /** @typedef {{a: Td}} */ ns.Td; /** @typedef {Td2} */ var Td2; /** @typedef {function(Td): ns.Td} */ let Td3; const Td4 = Td; const Td5 = ns.Td; /** @type {Td5} */ var td5; /** @const */ ns.Td6 = ns.Td;
/** @typedef {number} */ var Td7 = 5; /** @typedef {number} */ Foo.prototype.Td;
{ /** @typedef {string} */ let Local; /** @type {Local} */ let l; const l2 = 1; class InBlock {} /** @type {InBlock} */ var ib; function inBlock() {} var hoisted = 1; let a = 'x'; }
/** @type {Symbol} */ var sym; /** @const */ var mySym = Symbol('x'); const mySym2 = Symbol(); /** @const {symbol} */ Symbol.mine; ns[Symbol.iterator] = function() {}; /** @type {number} */ ns[Symbol.match]; ns[mySym] = 1;
const {x1, y1: {z1}, ...rest1} = ns; const [p1, , p2 = 1, ...p3] = e2; let {['k']: k1, m1 = 3, /** @type {string} */ t1} = ns; const {a: ca, En: cEn, e: {f: cef}} = ns; const {Td: cTd} = ns; const {Q: cq} = unknownThing;
for (const it of e2) { let q = it; } for (var i = 0, j = 1; i < 1; i++) { const z = i; } for (const k in ns) {} for (const [k, v] of Object.entries(ns)) {}
try {} catch (/** @type {string} */ err) {} try {} catch ({message}) {} try {} catch (err2) { var inCatch = err2; } try {} catch {}
switch (a) { case 1: let sw = 1; const sw2 = 'x'; class Sw {} break; default: var sw3; }
label: for (;;) { let lb; break label; }
/** @lends {ns} */ ({l: 1}); extendIt(ns, /** @lends {ns} */ {l1: 1, /** @type {string} */ l2: '', l3: function() {}}); extendIt(Q, /** @lends {NoSuch} */ {x: 1}); extendIt(Q, /** @lends {a} */ {x: 1}); extendIt(Q, /** @lends {En.prototype} */ {x: 1});
/** @constructor */ function Foo() {} extendIt(Foo.prototype, /** @lends {Foo.prototype} */ {m1: function() { return this; }, m2: 1, get m3() { return 1; }, [Symbol.iterator]: 1, ...ns}); extendIt(Foo, /** @lends {Foo} */ {s1: 1});
/** @const */ var or = or || {}; /** @const */ var or2 = or2 || function() {}; /** @const */ var or3 = ns || {}; var or4 = or4 || {};
/** @const */ var cast = /** @type {number} */ (ns.x); const cast2 = /** @type {!Foo} */ (x); const nw = new Foo(), nw2 = new ns.Q(), nw3 = new Foo.Bar; /** @const */ var call = foo(); const chain = ca2 = 1;
/** @const */ var tpl = 1; tpl = 2; implicit = 1; /** @type {number} */ implicit2 = 1; undefinedVar; /** @type {string} */ undeclared.prop; undeclared.prop2 = 1; window.w1 = 1; /** @type {number} */ window.w2; /** @type {number} */ var Infinity; var undefined; var Array; /** @type {number} */ var document;
goog.reflect.object(Foo, {a: 1}); goog.reflect.object(Foo, 1); goog.reflect.object(ns.nothing, {}); $jscomp.reflectObject(Foo, {b: 1});
var multi1 = 1, multi2; /** @type {number} */ var {dd1, dd2} = ns; /** @const */ var {dd3} = ns;
/** @desc hi */ var MSG_X = goog.getMsg('x'); /** @define {boolean} */ var DEF = false; /** @export */ var exp = 1; /** @param {number} x */ var justParams; /** @return {string} */ ns.justReturn; /** @type {function(number): string} */ var fnType = function(a) { return ''; }; /** @type {?} */ var unk; /** @type {*} */ var all; /** @type {number=} */ var opt; /** @type {NoType} */ var bad; /** @type {ns.No} */ var bad2;
ns.fnProp = function() {}; ns.fnProp = 1; ns.lit = {a: {b: {c: 1}}, 'q r': 1, d() {}}; ns.multi = ns.multi2 = function() {}; var v1 = function v2() { return v2; }, v3 = v1; ns.sub = {}; ns.sub.sub = {}; ns.sub.sub.f = () => 1;
var NaN = 1; var String; function Date() {} /** @constructor */ function RegExp() {} function dup(a) {} function dup(b) {} var dup; /** @constructor */ function dupC() {} /** @constructor */ function dupC() {}
