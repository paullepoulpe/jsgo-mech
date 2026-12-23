goog.provide('ns.a.b'); goog.provide('ns.c'); goog.provide('later.x'); var later = {};
goog.provide(''); goog.provide(x); goog.provide('.y');
var a = 1, {b, c: [d, , ...e], [f]: g = h, ...i} = a; var a; let l1 = a; const c1 = later.x + ns.a.b;
goog.loadModule(function(exports) { 'use strict'; goog.module('leg.one'); goog.module.declareLegacyNamespace(); exports = leg; return exports; });
goog.loadModule(function(exports) { goog.module('noleg.one'); var q = exports; return exports; });
function f1(p, {q, r: [s]}, t = p, ...u) {
  var p; var arguments; let q2 = arguments; function s() {} var v = 1; { var v, w; let v2; function f2() { return w + v2; } var s; }
  for (var x1 = 0, x2; ;) { let x1 = 2; x1; } for (let y1 of p) { y1; var y1a = y1; } for (const y2 in p) y2;
  if (a) var z = 1; else { var z; const z1 = z; } label: { var lab; break label; }
  switch (a) { case 1: let sw = 1; { let sw = 2; sw; } case 2: sw; var swv; default: function swf() {} class Swc {} }
  try { var tr; let tr1; } catch (er) { var er; let er2 = er; er; } finally { let fi; fi; } try {} catch { let no; }
  try {} catch ({m1, m2: [m3]}) { m1; m3; } while (a) { let wh; } do { let dw; } while (dw); with (a) { let wi; b; }
  return () => arguments + this;
}
(function named(named1) { var named; named; named1; })(); (function n2() { n2 = 1; let n2x = n2; })(); (function n3(n3) { n3; })(); (function n4() { let n4; function n5() {} n4; })();
var cls = class Inner extends Inner0 { [Inner]() { return Inner; } static { var st; let st2 = st; Inner; { let st3; var st; } } fld = Inner + arguments; ['cf'] = cls; m(a) { a; } };
class Outer extends Outer { [Outer]() {} [Outer] = 1; static sf = Outer; get g() { let g; return g; } set g(v) { v; } }
var arrow = (a1, arguments) => { arguments; a1; let a1; }; var arrow2 = arguments => arguments; const arrow3 = function() { return () => () => arguments; };
arguments; { let arguments = 1; arguments; (function() { return arguments; }); (() => arguments); } { function blk() {} blk; { blk; } } blk; let l1; function f1() {} class Outer {}
{ let l1 = l1; { var hoisted; } } hoisted; undefinedName; this.x; (function(e1, e1) {}); { class In {} In; let In; } function* gen() { yield gen; } async function as() { await as; }
