goog.module('m.legacy.inner');
goog.module.declareLegacyNamespace();
const legacy = goog.require('m.legacy');
const {Leg} = goog.require('m.legacy');
/** @param {Leg} a @param {legacy.Leg2} b */
exports = function(a, b) { new Leg; new legacy.Leg2; };
