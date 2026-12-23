/** @externs */
var ext = {};
var ext = {};
/** @const */ var ext = ext || {};
/** @type {number} */ var twice;
var twice = {};
var twice;
undefinedExtern.foo = 1;
undefinedExtern.foo.bar;
goog.forwardDeclare('x');
ext.a = undefinedValue;
ext.b = 1 + undefinedSum;
undefinedCall();
typeof undefinedType;
({k: undefinedKey});
var {pat: extPat} = ext;
/** @nosideeffects */ function pureFunction() {}
/** @nosideeffects */ ext.pure = function() {};
/** @nosideeffects */ var pureVar = function() {};
/** @constructor */ function ExtClass() {}
ExtClass.prototype = { get extGetter() {}, set extSetter(x) {} };
var redeclaredByJs = {};
/** @suppress {duplicate} */ var quietly = {};
