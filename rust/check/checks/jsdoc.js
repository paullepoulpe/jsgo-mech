/** @fileoverview Every rule of CheckJSDoc. @suppress {uselessCode} */
var ns = {};
/** @type {number} */ function f1() {}
(/** @type {number} */ (function() {}));
var a1 = /** @type {number} */ function() {};
/** @type {number} */ var b1, c1;
/** @type {{a: number}} */ var {a: d1} = ns;
/** @type {number} */ ns.a = 1;
/** @type {number} */ ns.b;
/** @type {number} */ ns['c'] = 1;
/** @type {number} */ b1 = 1;
(/** @type {number} */ c1) = 2;
[/** @type {number} */ ns.d, c1] = [1, 2];
/** @type {number} */ f1();
/** @type {number} */ if (a1) {}
x1 = {/** @type {number} */ a: 1, /** @type {number} */ get b() { return 1; }};
var x1;
function p1(/** number */ a, /** {b: number} */ {b}, /** !Array */ [c]) {}
for (/** @type {number} */ let i = 0; i < 1; i++) {}
try {} catch (/** @type {number} */ e) {}
/** @constructor */ ns.C = function() {};
/** @constructor */ ns.D = class {};
/** @return {number} */ ns.E = class {};
/** @return {number} */ var F1 = class {};
/** @param {number} a */ f1(1);
/** @this {Object} */ (function() {})();
/** @return {number} */ (function() { return 1; });
/** @return {number} */ (a1)['b'] = 3;
/** @return {number} */ a1.b;
/** @return {number} */ f1().b;
/** @nosideeffects */ function pure() {}
/** @modifies {this} */ function mod1() {}
/** @modifies {arguments} */ function mod2(a) {}
/** @desc hello */ var MSG_A = 1;
/** @desc hello */ var B_MSG = 1;
/** @desc hello */ ns.MSG_C = 1;
/** @desc hello */ ns.D_MSG = 1;
/** @desc hello */ ns.MSG_E;
/** @desc hello */ f1();
/** @meaning m */ var x2 = {/** @desc a */ MSG_F: 1, /** @desc b */ G: 2, /** @desc c */ 'MSG_H': 2};
/** @alternateMessageId 123 */ function f2() {}
/** @nocollapse */ ns.g = 1;
/** @nocollapse */ ns.C.prototype.g = 1;
/** @nocollapse */ var h1 = 1;
class K1 {
  /** @nocollapse */ static a() {}
  /** @nocollapse */ b() {}
  /** @constructor */ c() {}
  /** @implements {Foo} */ d() {}
  /** @extends {Foo} */ e() {}
  /** @interface */ f() {}
  /** @record */ static g() {}
  /** @abstract */ h() {}
  /** @abstract */ i() { return 1; }
  /** @abstract */ static j() {}
  /** @abstract */ get k() {}
  /** @abstract */ set l(a) {}
  /** @abstract */ ['m']() {}
  /** @abstract */ constructor() {
    /** @nocollapse */ this.a = 1;
    /** @abstract @return {number} */ this.b;
    /** @abstract */ this.c;
    /** @abstract @return {number} */ this.d.e;
    if (a1) { /** @abstract @return {number} */ this.f; }
    /** @typedef {number} */ this.t;
    /** @typedef {number} */ this.u = 1;
  }
  /** @type {number} */ n = 1;
  /** @template T */ o() {}
  /** @suppress {checkTypes} */ q() {}
  /** @suppress {checkTypes} */ r = 1;
  /** @suppress {checkTypes} */ ['s'] = 1;
  /** @suppress {checkTypes} */ ['t']() {}
  /** @usedViaDotConstructor */ v() {}
}
class K2 { /** @usedViaDotConstructor */ constructor() {} }
/** @abstract */ class K3 {}
/** @abstract */ var K4 = class {};
/** @abstract */ ns.K5 = class {};
/** @abstract */ var k6 = 1;
/** @abstract */ function f3() {}
/** @abstract */ function f4() { return 1; }
/** @abstract */ ns.f5 = function() {};
/** @abstract */ ns.C.prototype.f6 = function() {};
/** @abstract */ ns.C.prototype.f7 = function() { return 1; };
/** @abstract */ ns.C.prototype.f8;
/** @constructor @abstract */ function K7() { this.a = 1; }
/** @constructor @abstract */ ns.K8 = function() { this.a = 1; };
/** @constructor @usedViaDotConstructor */ function K9() {}
/** @constructor @usedViaDotConstructor */ var K10 = function() {};
/** @usedViaDotConstructor */ var k11;
/** @constructor */ var arrow1 = () => {};
/** @interface */ ns.arrow2 = () => {};
var arrow3 = /** @constructor */ () => 1;
var x3 = {
  /** @abstract */ a() {}, /** @abstract */ b: function() {}, /** @abstract */ c: 1,
  /** @suppress {checkTypes} */ d: 1, /** @suppress {checkTypes} */ ['e']: function() {},
  /** @suppress {checkTypes} */ ['f']: 1,
  /** @template T */ g: 1, /** @template T */ ['h']: function() {},
};
/** @param {number} a */ function rest1(...a) {}
/** @param {...number} a */ function rest2(...a) {}
/** @param {number} a @param {number} b */ function rest3(a, ...[b]) {}
/** @param {number} a @param {...number} b */ function rest4(a, ...[b]) {}
/** @param {number} b */ function rest5(a, ...c) {}
function rest6(/** number */ ...a) {}
function rest7(.../** ...number */ a) {}
function rest8(.../** number */ a) {}
function default1(/** number */ a = 1, /** number= */ b = 2, /** @type {number} */ {c} = {}) {}
/** @param {number} a */ function default2(a = 1) {}
/** @template T */ var t1;
/** @template T */ var t2 = function() {};
/** @template T */ var t3 = class {};
/** @template T */ ns.t4 = function() {};
/** @template T */ ns.t5 = 1;
/** @template T */ ns.t6;
/** @template T @param {T} a */ ns.t7;
/** @template T @type {function(T)} */ ns.t8;
/** @template T @type {T} */ ns.t9;
/** @template T @interface */ ns.t10;
/** @template T */ f1();
/** @template T */ ns['t11'] = function() {};
/** @typedef {number} */ var y1;
/** @typedef {number} */ ns.y2;
/** @typedef {number} */ ns.y3 = 1;
/** @typedef {number} */ ns.C.prototype.y4;
/** @typedef {number} */ ns['y5'];
/** @typedef {number} */ class Y6 {}
/** @typedef {number} */ ns.Y7 = class {};
/** @typedef {number} */ var Y8 = class {};
/** @typedef {number} */ function y9() {}
/** @typedef {number} */ let {y10} = ns;
/** @define {number} */ let z1 = 1;
/** @define {number} */ const z2 = 1;
/** @suppress {checkTypes} */ f1();
/** @suppress {checkTypes} */ ns.s1;
/** @suppress {checkTypes} */ if (a1) {}
/** @suppress {checkTypes} */ for (;;) { break; }
/** @suppress {checkTypes} */ { f1(); }
if (/** @suppress {checkTypes} */ (a1)) {}
f1(/** @suppress {missingRequire} */ (a1.b));
f1(/** @suppress {missingRequire, checkTypes} */ (a1.b));
f1(/** @suppress {checkTypes} */ (a1.b));
f1(/** @suppress {checkTypes} */ function() {});
/** @suppress {with} */ with (ns) {}
/** @suppress {with, checkTypes} */ with (ns) {}
/** @implicitCast */ ns.i1;
/** @implicitCast @type {number} */ ns.i2;
/** @closurePrimitive {asserts.fail} */ function cp1() {}
/** @closurePrimitive {asserts.fail} */ f1();
/** @closurePrimitive {asserts.fail} */ ns.cp2;
function ret1() { /** @const */ return 1; }
function ret2() { /** @type {number} */ return 1; }
function ret3() { /** @export */ return 1; }
function ret4() { /** @see foo */ return 1; }
function ret5() { /** @private */ return function() {}; }
function ret6() { /** @enum {number} */ return {}; }
/** @tsType {foo} */ function ts1() {}
/** @tsType {foo} */ f1();
/** @type {module$exports$foo} */ var n1;
/** @type {!Array<module$contents$foo.Bar>} */ var n2;
/** @param {module$exports$foo.Baz} a @return {module$other} */ function n3(a) {}
/** @legacyNamedTsExport */ goog.provide('jsdoc.test');
/** @legacyNamedTsExport */ f1();
