goog.module('test.module');
use(exports); exports.a = 1;
const Type = goog.requireType('a.Type'); const {Part, other: Renamed} = goog.requireType('b.Types');
const Fwd = goog.forwardDeclare('c.Fwd'); const Req = goog.require('d.Req'); const Alias = goog.x.y; const unusedModule = 5; let unusedLet = 1;
/** @type {Type} */ let typed = null; new Type(); Part.x; Renamed; Fwd; use(typed); function use(a) { return Type; }
function late() { return exports; } if (use) { exports; } class X extends Type {} const Two = goog.requireType('x'), Three = 1; Two;
const RegExp = 1; RegExp.$1; exports = {use, late, X}; exports.b = 2; use(exports);
