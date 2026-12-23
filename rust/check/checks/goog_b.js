goog.module('mod.a');
goog.module.declareLegacyNamespace();
const A = goog.require('lib.a');
const Late = goog.require('lib.late');
const wrong = goog.require('mod.Upper');
const Wrong = goog.requireType('mod.lower');
const {b, c: d} = goog.require('lib.a.b');
const {e: {f}} = goog.require('lib.x');
const {g = 1} = goog.require('lib.x');
const [h] = goog.require('lib.x');
let l = goog.require('lib.l');
var v = goog.require('lib.v');
let fd = goog.forwardDeclare('lib.fd');
let Never = goog.forwardDeclare('lib.Never');
const {fd2} = goog.forwardDeclare('lib.a');
const m1 = goog.require('lib.m1'), m2 = goog.require('lib.m2');
const A2 = goog.require('lib.a'), z = 1;
const {b: A3, c: b} = goog.requireType('lib.a');
const dyn = goog.requireDynamic('lib.a');
const awaited = async () => { const {q} = await goog.requireDynamic('lib.a'); };
goog.require('lib.bare');
goog.forwardDeclare('lib.fdbare');
goog.require('lib.a.b').foo();
f1(goog.require('lib.a'));
function f() { const x = goog.require('lib.a'); goog.module.get('lib.a'); fd = goog.module.get('lib.fd'); }
function f2() {
  fd = goog.module.get('lib.a');
  v = goog.module.get('lib.v');
  nowhere = goog.module.get('lib.v');
  this.x = 1;
  throw 1;
}
goog.module.get('lib.a');
goog.module('mod.other');
goog.module('mod.a');
goog.module.declareLegacyNamespace();
goog.module.declareLegacyNamespace(1);
var no = goog.module.declareLegacyNamespace();
lib.a.x; lib.a.b.b; lib.a.b.c.d; lib.a.b.other; lib.a.b; lib.bare; lib.bare.x.y; lib.fdbare.x; lib.fd;
lib.a['x']; lib.other; mod.a; mod.a.b; mod.lower.x();
/** @type {lib.a} */ let t1;
/** @type {!Array<lib.a.b.b>} */ let t2;
/** @type {lib.a.b.c.D} */ let t3;
/** @type {lib.bare.X} */ let t4;
/** @type {lib.a.b.other} */ let t5;
/** @type {A} */ let t6;
/** @param {lib.fd.x} a @return {lib.fdbare} */ function t7(a) {}
exports.x = 1;
exports.x = 2;
exports.y.z = 1;
exports = {x: 1};
exports = 1;
exports.w = 1;
if (A) { exports.q = 1; }
const chained = exports = 2;
/** @export */ exports.exported = 1;
/** @export */ function top1() { /** @export */ function inner() {} }
/** @export */ class Top2 { /** @export */ m() {} }
/** @export */ var top3 = {a: class { /** @export */ m() {} }};
/** @export */ const top4 = 1;
/** @export */ let top5 = 1;
this.x = 1;
const arrow = () => this;
class Fields { static x = this; static { this.y = 1; throw 1; } z = goog.module.get('lib.a'); }
throw 1;
for (const x of []) { throw this; }
