/** @fileoverview DisambiguateProperties. */
goog.provide('test.disambiguate');

/** @constructor */ function D1() { this.a = 1; this.b = 2; }
D1.prototype.m = function() { return this.a; };
/** @constructor */ function D2() { this.a = 'x'; this.c = 2; }
D2.prototype.m = function() { return this.a + this.c; };
/** @constructor @extends {D1} */ function D3() { D1.call(this); this.a = 3; this.z = 4; }
goog.inherits(D3, D1);
D3.prototype.m = function() { return this.b + this.z; };
/** @interface */ function DI() {} DI.prototype.im = function() {}; /** @type {number} */ DI.prototype.ip;
/** @constructor @implements {DI} */ function D4() { this.ip = 1; } D4.prototype.im = function() { return 1; }; D4.prototype.m = function() {};
/** @constructor @implements {DI} @extends {D2} */ function D5() { D2.call(this); this.ip = 2; } goog.inherits(D5, D2); D5.prototype.im = function() { return 2; };
/** @constructor */ function D6() { this.im = 1; this.ip = 2; this.title = 1; this.z = 1; }
/** @record */ function DR() {} /** @type {number} */ DR.prototype.rr; /** @type {string} */ DR.prototype.z;
/** @constructor */ function D7() { this.rr = 1; }
/** @param {!D1|!D4} x @param {?D2|undefined} y @param {!DI} i @param {!DR} r @param {!Object} o @param {*} s @param {{rr: number, q: string}} l */
function useAll(x, y, i, r, o, s, l) {
  x.m(); if (y) { y.m(); window['z'] = y.c; } i.im(); window['a'] = i.ip + r.rr + r.z + l.rr + l.q; window['o'] = o['x'] + 'abc'.length;
}
/** @template T */ class D8 { constructor(/** T */ a) { this.a = a; this.t = this; } static s() { return 1; } get g() { return this.a; } then() { return 1; } }
class D9 extends D8 { constructor() { super(1); this.z = 7; } g2() { return this.g + this.z; } }
/** @enum {string} */ var DE1 = {AA: 'a', BB: 'b'}; /** @enum {number} */ var DE2 = {AA: 1, BB: 2};
/** @enum {!D1} */ var DE3 = {AA: new D1, CC: new D3};
var ns1 = {a: 1, foo: function() { return 1; }}; var ns2 = {a: 2, foo: function() { return 2; }};
useAll(new D1, new D2, new D4, {rr: 1, z: 'q'}, {a: 1}, null, {rr: 1, q: 'a'}); useAll(new D4, new D5, new D5, new D6, new D7, new D6, {rr: 1, q: 'a'});
window['e'] = [DE1.AA, DE1.BB, DE2.AA, DE2.BB, DE3.AA.m(), DE3.CC.a, ns1.a, ns2.a, ns1.foo(), ns2.foo(), new D3().z, new D6().title, new D8(1).g, new D9().g2(), D8.s(), new D7().rr];
Object.defineProperties(D7.prototype, {a: {value: 1}, m: {get: function() { return 2; }}}); window['f'] = new D7().a + new D7().m;
window['r'] = new D1()[goog.reflect.objectProperty('a', D1.prototype)] + goog.reflect.object(D2, {a: 1, c: 2}); D7.prototype[JSCompiler_rename('b')] = 1;
/** @param {string} x */ function JSCompiler_rename(x) { return x; } /** @type {function(new:D1)} */ var DC = D3; new DC().m();
/** @type {!D1} */ var bad = /** @type {?} */ (new D7); bad.b = 1; /** @type {!Array<!D1|!D2>} */ var list = [new D1, new D2]; list.forEach(function(x) { window['g'] = x.a; });
/** @constructor @struct */ function DD1() { /** @const */ this.kk = new D1; } DD1.prototype.m = function() { return this.kk.a; }; DD1.instance = new DD1; window['k'] = DD1.instance.m();
