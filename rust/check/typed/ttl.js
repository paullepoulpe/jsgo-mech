/** @fileoverview Type transformations. */
/** @template T := cond(eq(T0, 'number'), 'string', 'boolean') =: @template T0 */
/** @param {T} x @return {R} @template T @template R := cond(eq(T, 'number'), 'string', T) =: */
function t1(x) { return /** @type {?} */ (x); }
var a1 = t1(1), a2 = t1('x'), a3 = t1(null);
/** @param {T} x @return {R} @template T @template R := mapunion(T, (x) => cond(eq(x, 'null'), none(), x)) =: */
function t2(x) { return /** @type {?} */ (x); }
/** @type {?string} */ var ns; /** @type {number|string|null} */ var nsn;
var b1 = t2(ns), b2 = t2(nsn), b3 = t2(1);
/** @param {T} x @return {R} @template T @template R := record({a: T, b: 'number'}) =: */
function t3(x) { return /** @type {?} */ (x); }
var c1 = t3('x'), c2 = c1.a, c3 = c1.b;
/** @param {T} x @return {R} @template T @template R := maprecord(T, (k, v) => record({[k]: type('Array', v)})) =: */
function t4(x) { return /** @type {?} */ (x); }
var d1 = t4({a: 1, b: 'x'}), d2 = d1.a;
/** @param {T} x @return {R} @template T @template R := typeOfVar('Array') =: */
function t5(x) { return /** @type {?} */ (x); }
var e1 = t5(1);
/** @param {T} x @return {R} @template T @template R := union(T, 'undefined') =: */
function t6(x) { return /** @type {?} */ (x); }
var f1 = t6(1), f2 = t6('');
/** @param {T} x @return {R} @template T @template R := cond(isTemplatized(T), templateTypeOf(T, 0), rawTypeOf(type('Array', T))) =: */
function t7(x) { return /** @type {?} */ (x); }
var g1 = t7([1]), g2 = t7(/** @type {!Array<string>} */ ([])), g3 = t7(1);
/** @param {T} x @return {R} @template T @template R := cond(sub(T, 'Object'), instanceOf(typeOfVar('Array')), cond(isUnknown(T), all(), unknown())) =: */
function t8(x) { return /** @type {?} */ (x); }
var h1 = t8({}), h2 = t8(1), h3 = t8(/** @type {?} */ (1));
/** @param {T} x @return {R} @template T @template R := cond(isRecord(T), 'number', cond(isConstructor(T) || isDefined('Array'), 'string', 'null')) =: */
function t9(x) { return /** @type {?} */ (x); }
var i1 = t9({a: 1}), i2 = t9(Array), i3 = t9(1);
/** @param {T} x @return {R} @template T @template R := cond(streq('a', 'b') || !eq(T, 'number'), printType('m', T), propType('length', type('Array', T))) =: */
function t10(x) { return /** @type {?} */ (x); }
var j1 = t10(1), j2 = t10('');
/** @param {T} x @return {R} @template T @template R := report('told', T) =: */
function t11(x) { return /** @type {?} */ (x); }
var k1 = t11(1);
/** @param {T} x @return {R} @template T @template R := nosuch(T) =: */
function t12(x) { return /** @type {?} */ (x); }
var l1 = t12(1);
/** @param {T} x @return {R} @template T @template R := cond(eq(T, 'NoType'), type('AlsoNot', T), templateTypeOf(T, 5)) =: */
function t13(x) { return /** @type {?} */ (x); }
var m1 = t13(1), m2 = t13([]);
/** @param {T} x @return {R} @template T @template R := mapunion(T, (x) => record({[x]: x})) =: */
function t14(x) { return /** @type {?} */ (x); }
var n1 = t14(ns);
var o1 = Promise.resolve(1).then((x) => Promise.resolve('x')), o2 = Promise.all([1, Promise.resolve('x')]);
