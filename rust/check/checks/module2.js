goog.module('test.module2'); goog.module.declareLegacyNamespace();
exports.a = 1; exports.b = exports.a; const [exports1] = []; { let exports = 3; exports = 4; } function f() { exports = 3; }
