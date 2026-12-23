/** @fileoverview DevirtualizeMethods, OptimizeCalls. @suppress {checkTypes,missingProperties} */
/** @constructor */ function MethodsA(x) { this.v = x; }
/** @noinline */ MethodsA.prototype.onlyOne = function(a, b) { window['m1'] = a; return this.v + b + (() => this.v)(); };
/** @noinline */ MethodsA.prototype.withArguments = function() { window['m2'] = arguments; return this; };
/** @noinline */ MethodsA.prototype.same = function(q) { window['m3'] = q; return this; };
/** @constructor */ function MethodsB(x) { this.v = x; }
/** @noinline */ MethodsB.prototype.same = function(q) { window['m3'] = q; return this; };
MethodsB.prototype = {
  /** @noinline */ inLiteral: function(z) { window['m4'] = z; var that = this; return function() { return that.v; }; },
  other: function() { return 1; }
};
/** @noinline */ MethodsB.staticOne = function(x) { window['m5'] = [x, this]; };
/** @noinline */ MethodsB.prototype.asValue = function(x) { window['m6'] = [x, this]; };
/** @noinline @const */ MethodsB.prototype.constant = function(x) { window['m7'] = [x, this]; };
if (window['cond']) { /** @noinline */ MethodsB.prototype.inIf = function(x) { window['m8'] = [x, this]; }; }
/** @noinline */ function methodsUse(/** MethodsA */ a, /** MethodsB */ b, /** ? */ c) {
  window['r'] = [a.onlyOne(1, 2), a.onlyOne(c, 3), a.withArguments(1), a.same(1), b.same(2), b.inLiteral(5), b.other()];
  MethodsB.staticOne(1); MethodsB.staticOne(c); b.asValue(1); window['r2'] = b.asValue; b.constant(1); b.constant(2); b.inIf(1);
  a.onlyOne(1, 2).foo.same(4);
}
methodsUse(new MethodsA(1), new MethodsB(2), window['c']); methodsUse(new MethodsA(3), new MethodsB(4), 5);
window['cr'] = [goog.object.create('a', 1, 'b', window), goog.object.create(), goog.object.createSet('a', 'b', 3), goog.object.createSet(window['x']), goog.object.create(window['x'], 1), goog.object.create(1, 2, 3.5, 4)];
