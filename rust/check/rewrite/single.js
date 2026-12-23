goog.module('m.single');
const named = goog.require('m.named');
const {Cls: C, two, En} = goog.require('m.named');
const Thing = goog.require('old.ns.Thing');
const ns = goog.require('old.ns');
const {Thing: T2} = goog.require('old.ns');
goog.require('old.ns.Thing');
/** @type {C|named.Cls|Thing|ns.Thing|T2} */ let all;
/** @extends {C} */
class Single extends C {
  /** @param {named.Cls} a @return {!Single} */ method(a) { const Thing = a; /** @type {Thing} */ let q; return new Single(a); }
}
named.direct(); named.Cls.make(); (0, named.fn)(); two; ({two, k: two, En});
new T2; new Thing(); ns.Thing;
function shadows(m) { return named.fn; }
function shadows2(old) { new Thing(); return Thing; }
exports = Single;
