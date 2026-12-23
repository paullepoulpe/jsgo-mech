goog.module('m.fwd');
let late = goog.forwardDeclare('m.late');
let {In} = goog.requireType('m.late');
let filled = goog.forwardDeclare('m.named');
/** @type {late.In|In} */ let a;
/** @param {late.In} x */ exports.f = function(x) { filled = goog.module.get('m.named'); filled.fn(); };
/** @return {In} */ exports.g = () => null;
