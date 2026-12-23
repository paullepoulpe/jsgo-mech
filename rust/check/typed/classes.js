/** @constructor @param {string} a */ function Old(a) { /** @type {number} */ this.x = 1; this.y = a; /** @const */ this.z = 'z'; this.w; }
/** @type {number} */ Old.prototype.p = 1;
Old.prototype.q = function(a, b) { return a; };
/** @param {string} a @return {number} */ Old.prototype.r = function(a) { return 1; };
Old.prototype.stub;
/** @type {string} */ Old.prototype.typedStub;
Old.staticStub;
Old.prototype.obj = {a: 1};
/** @constructor @extends {Old} */ function Sub() {}
goog.inherits(Sub, Old);
/** @override */ Sub.prototype.r = function(b) { return 2; };
Sub.prototype.q = function(x, y, z) {};
/** @constructor @extends {Old} */ var Sub2 = function() {};
$jscomp.inherits(Sub2, Old);
goog.addSingletonGetter(Sub2);
goog.addSingletonGetter(NotThere);
/** @constructor */ function Proto() {}
Proto.prototype = {a: 1, /** @type {string} */ b: 'x', c: function() {}, /** @return {number} */ d() { return 1; }, get e() { return 1; }, set e(x) {}};
/** @constructor */ function Proto2() {}
Proto2.prototype = Object.create(Old.prototype);
/** @constructor */ function Mix() {}
goog.mixin(Mix.prototype, Old.prototype);
/** @interface */ function I() {}
/** @param {number} a @return {string} */ I.prototype.m = function(a) {};
I.prototype.s;
/** @type {number} */ I.prototype.n;
/** @constructor @implements {I} */ function Impl() {}
Impl.prototype.m = function(a) { return ''; };
Impl.prototype.s;
Impl.prototype.n;
/** @record */ function R() {}
/** @type {number} */ R.prototype.a;
/** @type {string|undefined} */ R.prototype.b;
/** @interface @extends {I} */ function I2() {}
class A { constructor(a, b = 1) { this.a = a; /** @type {string} */ this.b; } static s() { return 1; } m(x) {} get g() { return 1; } set g(v) {} /** @return {string} */ get h() { return ''; } /** @param {number} v */ set i(v) {} }
class B extends A { constructor() { super(1); } /** @override */ m(y) {} static s() {} }
class C extends B {}
class D extends (function() { return A; })() {}
class E extends Unknown {}
class E2 extends goog.nothing.Here {}
/** @extends {A} */ class F extends (0, A) {}
/** @template T */ class G { /** @param {T} t */ constructor(t) { /** @type {T} */ this.t = t; } /** @return {T} */ get() { return this.t; } /** @param {function(T): U} f @return {!G<U>} @template U */ map(f) {} }
/** @extends {G<string>} */ class H extends G { constructor() { super(''); } }
/** @interface */ class IF { /** @return {number} */ n() {} }
/** @record */ class Rec { constructor() { /** @type {string} */ this.name; } }
/** @implements {IF} */ class K { n() { return 1; } }
/** @abstract */ class Abs { /** @abstract */ go() {} }
/** @struct */ class St {}
/** @dict */ class Di {}
/** @final */ class Fi {}
class Fields { a = 1; b; /** @type {string} */ c = 'x'; static d = 2; static /** @const */ e = 'e'; ['f'] = 1; static { this.z = 1; } /** @const */ g = 3; h = new Old(''); i = A; }
const Expr = class Named { m() { return Named; } };
let Expr2 = class {};
var o = {Inner: class { m() {} }, /** @constructor */ Fn: function() {}};
o.Other = class extends A {};
class Sym { [Symbol.iterator]() { return null; } static [Symbol.hasInstance](x) { return true; } get [Symbol.toStringTag]() { return ''; } ['computed']() {} [Symbol.species] = 1; }
/** @constructor */ var Ctor;
/** @interface */ var Iface;
/** @constructor */ var Alias = Old;
/** @interface */ var AliasI = Old;
/** @record */ var AliasR = I;
/** @constructor */ var AliasC = I;
/** @const */ var Al = Old;
/** @const */ var Al2 = A, Al3 = B;
const Al4 = G;
/** @type {Al4<number>} */ var useAl4;
/** @constructor @private */ function Priv() {}
/** @constructor */ function Object2() {}
/** @constructor @extends {string} */ function BadBase() {}
/** @constructor @implements {Old} */ function BadImpl() {}
/** @extends {Old} */ function NoCtor() {}
/** @implements {I} */ function NoCtor2() {}
/** @constructor @extends {Cyc2} */ function Cyc1() {}
/** @constructor @extends {Cyc1} */ function Cyc2() {}
/** @this {Old} */ function withThis() { this.x; this.qq = 1; }
/** @this {Old} */ Old.withThis2 = function() {};
Old.prototype.nested = function() { this.late = 1; var f = () => { /** @type {number} */ this.arrow = 1; }; function g() { this.no = 1; } };
/** @constructor @template T, U */ function Tpl() { /** @type {T} */ this.a; }
/** @return {U} */ Tpl.prototype.get = function() { /** @type {T} */ var x; };
/** @constructor @extends {Tpl<string, number>} */ function TplSub() {}
/** @override */ TplSub.prototype.get = function() {};
A.prototype.added = 1; A.prototype.addedF = function() { return this; }; A.stat = {}; A.stat.deep = function() {};
if (Math.random()) { A.prototype.cond = function() {}; Old.cond = function() {}; }
/** @suppress {duplicate} */ var A2 = 1; var A2 = 'x';
new A(1).foo = function() {}; (new A).bar = 1;
