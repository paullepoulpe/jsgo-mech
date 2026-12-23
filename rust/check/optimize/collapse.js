/** @fileoverview Aliases of global names, names that become variables. */
goog.provide('c.one');
goog.provide('c.two.three');
goog.provide('c.late');

c.one.fn = function(a) { return a + c.one.value; };
c.one.value = 5;
c.one.obj = {a: 1, b: {c: 2, 'd-e': 3, f() { return 4; }}, 'quoted': 5, 7: 8, toString: function() { return 'x'; }};
c.one.self = function() { return this.a; };
c.two.three.x = c.two.three.y = function(a) { return a; };
c.two.three.$dollar$ = 3;
/** @const */ c.two.three.K = 4;
/** @type {number} */ c.two.three.stub;
c.two.three.later;
function setLater() { c.two.three.fromLocal = 3; c.two.three.deep = {a: 1}; }
/** @constructor */ c.one.Klass = function() { this.a = 1; };
c.one.Klass.stat = 1;
/** @constructor @extends {c.one.Klass} */ c.one.Sub = function() { c.one.Klass.call(this); };
goog.inherits(c.one.Sub, c.one.Klass);
c.one.Klass.prototype.m = function() { return c.one.Klass.stat; };
/** @enum {number} */ c.one.Enum = {A: 1, B: 2, C: 4};
/** @nocollapse */ c.one.keep = {a: 1};
c.one.or = c.one.or || {};
c.one.or.a = 1;

function localAlias(q) {
  var o = c.one.obj;
  var k = c.one.Klass;
  var f; f = c.one.fn;
  var again = c.one.fn; again = q;
  var K2 = c.one.Klass;
  if (q) K2 = c.one.Sub;
  var e = c.one.Enum;
  var inner = function() { return e.B + o.b.c + new k().a + k.stat; };
  hoisted(o.a);
  function hoisted(z) { return z + e.A + f(1); }
  for (var i = 0; i < 3; i++) { var inLoop = c.one.obj; q(inLoop.a); }
  return [o.a, o.b.c, k.stat, new K2(), K2.stat, f(2), again(3), inner];
}
var alias = c.one.obj;
var alias2 = c.one;
var aliasK = c.one.Klass;
c.late.K = c.one.Klass;
c.late.K.more = 5;
c.late.K.stat = 6;
var twice = c.one.obj; twice = null;
use(alias.a, alias.b.c, alias2.value, aliasK.stat, new c.late.K(), c.late.K.more, twice);
function use(var_args) { window.console.log(arguments, _exp); }
var _exp = c.one.fn;
var a$b = 1;
var a = {}; a.b = 2; a.c = {}; a.c.d = 3; use(a.b, a$b, a.c.d, a['x']);
var withDelete = {}; withDelete.x = 1; withDelete.y = 2; delete withDelete.x; use(withDelete.y);
var owns = {a: 1}; use(owns.hasOwnProperty('a'), owns.a);
var passed = {a: 1, b: {c: 2}}; use(passed); use(passed.b.c);
var cond = window.x ? {a: 1} : {a: 2}; use(cond.a);
var maybe = window.maybe || {a: 1}; use(maybe.a);
var named = function inner() { inner.count = (inner.count || 0) + 1; return named.count; }; use(named());
var chained; use(chained = c.one.fn, chained(3));
while (window.loop) { var looped = {a: 1}; looped.b = 2; use(looped.a, looped.b); }
var getter = {get a() { return 1; }, set a(v) {}, b: 2}; use(getter.a, getter.b);
var F = function() {}; F.x = 1; F.y = function() { return F.x; }; use(F.x, F.y(), F);
function Decl() {} Decl.x = 1; Decl.y = {z: 1}; use(Decl.x, Decl.y.z);
(function() { Decl.w = 5; F.w = 6; c.one.fromFn = 7; })(); use(Decl.w, F.w, c.one.fromFn);
use(setLater, localAlias, c.two.three.x(1), c.two.three.y(2), c.two.three.K, c.two.three.fromLocal, c.two.three.deep.a, c.two.three.stub, c.two.three.$dollar$,
  c.one.Enum.A, c.one.Enum.C, c.one.obj.b.f(), c.one.obj['quoted'], c.one.self(), c.one.keep.a, c.one.or.a, c.one.Sub.stat, new c.one.Sub().m());
