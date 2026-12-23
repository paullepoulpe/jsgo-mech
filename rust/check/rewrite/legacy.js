goog.module('m.legacy');
goog.module.declareLegacyNamespace();
/** @constructor */ function Leg() {}
class Leg2 { m() { return Leg2; } }
/** @typedef {Leg} */ let LT;
exports = {Leg, Leg2, LT};
exports.more = 1;
/** @type {exports.Leg} */ let w;
/** @type {m.legacy.Leg} */ let w2;
