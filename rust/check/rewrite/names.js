goog.provide('gn.a.b'); goog.provide('gn.k');
/** @constructor */ gn.k.C = function() {}; gn.k.C.prototype.m = function() { return gn.k.C.s; }; gn.k.C.s = 1; gn.k.C.prototype = {}; gn.k.C.prototype.x.y.z;
/** @enum {number} */ gn.k.E = {A: 1, B: 2}; /** @interface */ gn.k.I = function() {}; var gI = gn.k.I;
gn.a.b = {x: 1, y: {z: 2, get q() { return 1; }, set q(v) {}, m() {}}, toString: function() {}, 'quoted-1': 2, 'quoted2': 3};
var lit = {before: 1, ...gn.a.b, after: 2}; var cond = lit || {c1: 1}; var tern = lit ? {t1: 1} : {t2: 2}; var andd = lit && {n1: 1};
/** @nocollapse */ lit.nc = 1; delete gn.a.b.x; delete lit.after; gn.a.b.hasOwnProperty('x'); lit?.propertyIsEnumerable('y'); gn.a.b.y?.z;
function gf() { lit.local = 1; var lit2 = 3; lit2.no = 1; (lit.nested = 4); gf.st = 1; /** @nocollapse */ lit.lnc = 2; return lit.before; } gf.st2 = gf.st;
class K1 { static sm() { return super.x; } static f = 1; static g = K1; static { K1.inStatic = 1; } m() {} get acc() { return 1; } static get sacc() { return 2; } static ['c' + 1]() {} }
const K2 = class Inner { static a() { return Inner; } static b() { return K2; } }; class K3 extends K1 { constructor() { super(); } } var K4 = class extends gn.k.C {}; goog.inherits(gn.k.C, K1); goog.addSingletonGetter(gn.k.C);
for (var li in lit) { lit.inLoop = {p: 1}; var inl = {r: 1}; } for (var lo of [1]) {} for (gn.lp in lit) {} while (li) { var wh = {s: 1}; wh.s; }
var {d1, d2: dd2, ...rst} = lit; ({before: gn.dst, after: K1.dst} = lit); [gn.arr, li] = [1]; var [ar1 = lit.before] = [];
gn.inc++; gn.add += 2; var u; var u2; u2 = {uu: 1}; var tw = gn.twin = {v: 1}; gn.twice = 1; gn.twice = 2; gn.stub; /** @type {number} */ gn.stubDoc;
Object.defineProperties(gn.k, {dp1: {get() { return 1; }}, dp2: {value: 1}}); Object.defineProperties(gf, {'dp3': {value: 1}});
new gn.k.C(lit.before); typeof lit.before; lit.before + 1; if (lit.before) {} f0(lit.before, ...lit.arr); gn.a.fn(1); (0, gn.a.fn)(1); lit.before ? lit.x1 : lit.x2; lit = lit || {}; gn.a = gn.a || {}; var cma = (lit.x3, lit.x4); throw lit.x5; function f0(p = lit.x6) { return lit.x7; }
try { lit.x8 && lit.x9; } catch (e) { e.x; lit.x10 ?? 1; } lbl: { let blk = lit; blk.a; { gn.block = {i: 1}; } } `${lit.t}`; lit.a[lit.i]; (/** @type {?} */ (lit.cast)).x; arguments.x; this.gthis = 1; undefd.x = 1; undefd2.y;
gn.k.C.prototype.hasOwnProperty('m'); $jscomp$inherits(K4, K3); K4.mixin(K4, K3); gn.fnn = function named() { named.x; gn.fnn.y = 1; }; gn.arrow = () => { gn.fnn.z = 1; }; var a2 = {b2: {c2: {d2: function() { return super.x; }}}}; a2.b2.c2.d2.e2 = 1;
