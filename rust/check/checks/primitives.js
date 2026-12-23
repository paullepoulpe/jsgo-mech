goog.provide('prim.ns'); goog.provide('primFn'); goog.provide('PrimClass'); goog.provide('primWeak'); goog.provide('primVar');
function primFn() {}
class PrimClass {}
function outerFn() { function primFn() {} }
{ function primFn() {} }
/** @type {Object} */ prim.ns = {};
/** @type {!Object} */ var primWeak = {};
/** @type {!Object<string>} */ var primVar = {};
/** @type {Object} */ prim.other = {};
goog.addDependency('a', [], []);
var dep = goog.addDependency('b', [], []);
function inFn() { goog.addDependency('b', [], []); goog.forwardDeclare('no.where'); }
if (dep) { goog.addDependency('c', [], []); goog.forwardDeclare('in.if'); }
goog.forwardDeclare('fwd.A'); goog.forwardDeclare('fwd.A'); goog.forwardDeclare(); goog.forwardDeclare(1);
goog.forwardDeclare('a', 'b');
var fwd = goog.forwardDeclare('fwd.B');
goog.setCssNameMapping();
goog.setCssNameMapping(1);
goog.setCssNameMapping({}, 1);
goog.setCssNameMapping({}, 'BY_PART', 1);
goog.setCssNameMapping({a: 1});
goog.setCssNameMapping({a() {}});
goog.setCssNameMapping({'a-b': 'c', '--x': 'd', 'e-f': 'g', 'a-b': 'z'});
goog.setCssNameMapping({'a': 'b', 'c': 'd', 'a-c': 'x', 'c-a': 'd-b', 'averylongname1': 'z', 'a-averylongname1': 'q'}, 'BY_WHOLE');
goog.setCssNameMapping({'a': 'b'}, 'OTHER');
goog.weakUsage(); goog.weakUsage(a.b); goog.weakUsage(a.b()); goog.weakUsage(a, b); goog.weakUsage(1, b);
JSCompiler_renameProperty(); JSCompiler_renameProperty('a'); JSCompiler_renameProperty('a.b', x);
JSCompiler_renameProperty(x); JSCompiler_renameProperty('a', 1, 2);
goog.reflect.objectProperty('a.b'); goog.reflect.objectProperty(); goog$reflect$objectProperty(1);
/** @constructor */ var Base = function() {};
/** @constructor @extends {Base} */
prim.Sub = function(a) { prim.Sub.base(this, 'constructor', a, 1); };
goog.inherits(prim.Sub, Base);
prim.Sub.prototype.go = function() { prim.Sub.base(this, 'go', prim.Sub.base(this, 'go')); };
prim.Sub.prototype.go2 = function() { prim.Sub.base(this, 'go'); };
prim.Sub.prototype.go3 = function() { prim.Sub.base(1, 'go3'); };
prim.Sub.prototype.go4 = function() { prim.Sub.base(this); prim.Sub.base(this, x); prim.Sub.base(); };
prim.Sub.prototype.go5 = function() { Base.base(this, 'go5'); };
prim.Sub.prototype.go6 = function() { return function() { prim.Sub.base(this, 'go6'); }; };
prim.Sub.prototype.go7 = function() { return () => prim.Sub.base(this, 'go7'); };
prim.Sub.notMethod = function() { prim.Sub.base(this, 'x'); };
prim.Sub.base(this, 'x');
Other.prototype.x = function() { prim.Sub.base(this, 'x'); };
/** @constructor */ function FnSub() { FnSub.base(this, 'constructor'); }
goog.inherits(FnSub, prim.UPPER.Base_$CONST);
FnSub.prototype.m = function() { FnSub.base(this, 'm'); };
/** @constructor */ function BadSub() { BadSub.base(this, 'x'); BadSub.base(x); BadSub.base(this); }
BadSub.prototype.a = 1;
goog.inherits(BadSub, Base);
/** @constructor */ function NoInherits() { NoInherits.base(this, 'constructor'); }
NoInherits();
class Es6 extends prim.Sub { constructor() { Es6.base(this, 'constructor'); } m() { Es6.base(this, 'm'); prim.Sub.base(this, 'm'); }
  static s = Es6.base(this); n() { var f = function() { Es6.base(this, 'n'); }; } }
var anon = class Named extends Es6 { m() { Es6.base(this, 'm'); anon.base(this, 'm'); } };
x().base(this, 'a'); this.base(1);
