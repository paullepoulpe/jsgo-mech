// InlineSimpleMethods, InlineProperties, DeadPropertyAssignmentElimination, OptimizeCalls, DeadAssignmentsElimination.
/** @constructor */ function Simple(/** number */ a) { /** @type {number} */ this.sa = a; /** @type {{sb: {sc: number}}} */ this.sdeep = {sb: {sc: a}}; /** @type {number} */ this.kind = 7; }
/** @return {number} */ Simple.prototype.getSa = function() { return this.sa; };
/** @return {number} */ Simple.prototype.getSc = function() { return this.sdeep.sb.sc; };
/** @return {number} */ Simple.prototype.getFive = function() { return 5; };
Simple.prototype.nothing = function() {};
/** @noinline @return {number} */ Simple.prototype.getPinned = function() { return this.sa; };
/** @return {!Simple} */ Simple.prototype.self = function() { window['q'](1); return this; };
/** @const {number} */ Simple.LIMIT = 40;
/** @type {string} */ Simple.prototype.label = 'lbl';
/** @constructor @extends {Simple} */ function SimpleSub() { Simple.call(this, 3); /** @type {boolean} */ this.flagged = !0; }
SimpleSub.prototype = Object.create(Simple.prototype);
/** @return {boolean} */ SimpleSub.prototype.isFlagged = function() { return this.flagged; };
window['c0'] = function(/** !Simple */ s, /** !SimpleSub */ t, /** ?Simple */ n) {
  s.nothing(); t.nothing(); s.self().nothing(); window['z'](s.getSa(), s.getSc(), s.getFive(), t.self().getSa(), s.getPinned(), t.self().getFive(), s.nothing());
  window['z'](s.kind, t.kind, n.kind, Simple.LIMIT, s.label, t.label, s.self().label, t.flagged, t.isFlagged());
  return new Simple(window['m']) || new SimpleSub();
};
window['c1'] = function(/** !Simple */ s, /** ? */ o) {
  s.sa = 1; s.sa = 2; o.w1 = 1; o.w2 = 2; o.w1 = 3; window['z'](o.w2); o.w2 = 4; o.w2 += 1; o.w2 = 5; o.w3 = o.w3 = 1; o.w1 = s.sa; o.w1 = 9; this.t1 = 1; this.t1 = 2; o.deep.w4 = 1; o.deep.w4 = 2; o.deep.w4 = o.deep; o.deep.w4 = 3;
  if (o) { o.w1 = 8; o.w1 = 7; } o.w5 += 1; o.w5 = 4; o.w6 = 1; o = s; o.w6 = 2; o.length = 1; o.length = 2; o.w7 = 1; o ? o.w7 : 1; o.w7 = 2; return function() { };
};
window['c2'] = function(/** ? */ s, /** ? */ o) {
  s.sa = 1; s.sa = 2; o.w1 = 1; o.w2 = 2; o.w1 = 3; window['z'](o.w2); o.w2 = 4; o.w2 += 1; o.w2 = 5; o.w3 = o.w3 = 1; o.w1 = s.sa; o.w1 = 9; this.t1 = 1; this.t1 = 2; o.deep.w4 = 1; o.deep.w4 = 2; o.deep.w4 = o.deep; o.deep.w4 = 3;
  if (o) { o.w1 = 8; o.w1 = 7; } o.w5 += 1; o.w5 = 4; o.w6 = 1; o = s; o.w6 = 2; o.length = 1; o.length = 2; o.w7 = 1; o ? o.w7 : 1; o.w7 = 2; o.w8 = 1; o.x.w8 = 2; o.w8 = 3;
};
/** @noinline */ function ret1(/** ? */ a) { if (a) { return window['x']; } window['y'](a); return [1, 2]; }
/** @noinline */ function ret2(/** ? */ a) { window['y'](a); return a + 1; }
/** @noinline */ function ret3() { arguments[0](); return window['zz'](); }
var ret4 = window['cc'] ? function(a) { window['y'](a); return a.foo(); } : function() { window['y'](5); return 1; };
ret1(window['1']); ret1(window['2']); ret2(1); window['z'](ret2(2)); ret3(window['3']); ret4(window['4']); ret4.call(null, 5);
function par1(a, b, c, d) { window['y'](a, c, d); window['y'](a, c); } par1(1, 2, 3); par1(1, window['a']++, 4); par1(1, 6);
function par2(a, b, c) { window['y'](b); window['y'](b, b); } par2(window['a'](), 2, 5); par2(1, 3, window['b'](), 4, 5, window['c']()); par2.call(this, 1, 2, 3); par2(1, void 0);
function par3(a, b) { window['y'](a, b); window['y'](b, a); } par3(window['f'](), 'same'); par3(window['g'](), 'same'); par3(3, 'same');
function par4(a, b, c) { window['y'](a, b, c); window['y'](b, a); } par4(par4x, window['f'](), 1); par4(par4x, 2, 1); function par4x() { window['y'](par4, par4x); }
function par5(a, b) { window['y'](a); arguments[1] = 3; window['y'](a, b); } par5(1, 2); par5(1, 2);
function par6(a, b) { window['y'](a); window['y'](a, b); } par6(1, 2); new par6(1, 3); window['par6'] = par6; if (par6 instanceof Object) { par6(1, 4); }
function par7(a, b) { window['y'](a); window['y'](a, b); } par7(1, 2); new par7(1, 3); if (par7 instanceof Object) { typeof par7; par7(1, (window['s'](), 4)); }
function par8(a, b, c) { window['y'](1); window['y'](c); } par8((window['s'](), 4), (window['s'](), window['t']()), 1); par8(1, 2, 3); par8(1, 2);
/** @constructor */ function ParObj() { this.v = 1; } ParObj.prototype.meth = function(a, b, c) { window['y'](this.v, a, b); window['y'](a, b); return a; };
ParObj.prototype.meth2 = function(a, b) { window['y'](this.v, a); window['y'](this.v, this); return a; };
new ParObj().meth(1, window['f'], 3); new ParObj().meth(1, 2); new ParObj().meth2(window['a'], 1); new ParObj().meth2(window['b'], 1);
window['live0'] = function(a, b) { var x = 1; x = a; window['y'](x); x = 5; x = b + 1; window['y'](x); x = 9; };
window['live1'] = function(a, b) { var x; if (a) { x = 1; } else { x = 2; return x; } a = 3; b++; ++b; b += 4; };
window['live2'] = function(a, b) { var x = window['f'](); x = 1; for (x = 0; x < 5; x++) { a = x; } for (b in a) { b = 1; } do { x--; } while (x = a--); a++; };
window['live3'] = function(a, b) { try { a = window['f'](); b = 1; a = window['f'](); } catch (e) { e = 1; window['y'](a); } finally { b = 1; } a = a; b = a = 1; };
window['live4'] = function(a, b) { a = b, a = a + 1, window['y'](a); (a = 1) && (a = 2); b = a ? (a = 1) : (a = 2); return (b = 3) || (b, 1); };
window['live5'] = function(a, b) { a = 1; b = arguments[0]; b = 2; };
window['live6'] = function(a, b) { switch (a = b) { case b = 1: a = 1; break; default: a = 2; } while (a = window['f']()) { a = 1; } a = window['h'] + (a = 1) + a; };
window['live7'] = function(a, b) { var i; for (i = 0; window['c']; i++) { window['f'](); } for (i = 1, b = 2; ; i = 3) { window['f'](); } };
window['live8'] = function(a) { a.b = (a = 1); a[a = 2]++; a[a = 3] = (a = 4); window['y'](a |= 2); };
