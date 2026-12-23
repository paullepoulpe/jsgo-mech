goog.module('m.named');
/** A class. @final */
class Cls { /** @param {!Cls} o @param {Local=} l */ constructor(o, l) { this.o = o; } static make() { return new Cls(null); } }
class Local {}
/** @typedef {{a: Cls}} */
let Td;
/** @const {number} */ const one = 1, two = 2, three = one + two;
/** @return {Td} */ function fn() { const one = 3; exports.late = one; return {a: new Cls(null)}; }
var v1 = 1, v2;
/** @enum {string} */ const En = {A: 'a'};
let noValue;
const {d1, d2: renamed} = {d1: 1, d2: 2};
exports = {Cls, Td, two, fn, v2, En, noValue, d1};
exports.renamed = renamed;
exports.direct = function() { return exports.two + exports.direct(); };
/** @type {number} */ exports.typed;
/** @type {exports.Cls} */ exports.typed2 = new Cls(null);
if (v1) { exports.cond = v1; }
