goog.module('m.obj');
var S = goog.require('m.single'), other = 3, N = goog.require('m.named');
/** @typedef {number} */ let Num;
function f() {}
/** An export. */
exports = {
  /** @const */ a: 1, f, Num, S, 'q': 2, get g() { return 1; }, m() { return exports.a; }, sub: {x: 1},
};
exports.a = 2;
new S(null); /** @type {S} */ let s; N.fn();
