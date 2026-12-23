/** @fileoverview @suppress {checkTypes,missingProperties,const} */
/** @constructor */ var OnlyB = function() { this.x = 1; };
OnlyB.prototype.get = function() { return this.x + window['a']; };
OnlyB.prototype.other = function() { return this.get() + 1; };
OnlyB.staticPart = [1, 2, {a: 'b'}];
/** @constructor */ function BothBC() { this.y = window['y']; }
BothBC.prototype.run = function() { return this.y; };
/** @constructor @extends {BothBC} */ function SubD() { BothBC.call(this); }
goog.inherits(SubD, BothBC);
SubD.prototype.run = function() { return 2 + window['z']; };
var onlyG = function() { return cycleOne(3); };
function cycleOne(n) { window['one'] = n; return n ? cycleTwo(n - 1) : 1; }
function cycleTwo(n) { window['two'] = n; return n ? cycleOne(n - 1) : 2; }
var fixedValue = window['fixed'];
var usesFixed = function() { return fixedValue + Math.random(); };
var literal = {a: [1, 'x'], b: null, c: function() { return onlyInF(); }};
var alias = usesFixed;
/** @noinline */ function onlyInF() { return window['f']; }
/** @noinline */ function noinlineF(x) { window['nof'] = x; return x; }
var both = function() { return new OnlyB().other(); };
var lateValue; lateValue = function() { window['late'] = 1; };
var twice = function() { window['twice'] = 1; }; twice = function() { window['twice'] = 2; };
var sym = {}; sym[Symbol.iterator] = function() { return window['sym']; };
var props = function() { window['p'] = 1; };
Object.defineProperties(props.prototype, {'q': {get: function() { return window['q']; }}});
/** @pureOrBreakMyCode */ var pure = noinlineF({z: 1});
