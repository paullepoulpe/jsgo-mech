undeclared1; undeclared1; typeof undeclared2; undeclared2;
undeclared3 = 1; x.y = undeclared4.foo;
var early = later + 1; var later = 2; later;
early2(); var early2 = function() { return never; };
useLet; let useLet = 1; useConst(); const useConst = 2; new UseClass(); class UseClass {}
var self1 = self1 || {}; var self2 = {} || self2; var self3 = (self3 || 1) || 2; var self4 = 1 + self4;
var dup1 = 1; var dup1 = 2; var dup2; function dup2() {} function dup3() {} function dup3() {}
function dup4() {} var dup4 = 1;
let dup5 = 1; let dup5 = 2; const dup6 = 1; const dup6 = 2; class dup7 {} class dup7 {}
let dup8; var dup8; var dup9; let dup9; let dup10; function dup10() {} function dup11() {} let dup11;
/** @suppress {duplicate} */ var dup12 = 1; var dup12 = 2;
var redeclaredByJs = 5; var redeclaredByJs = 6; var quietly = 3; var ext = {};
if (dup1) { var inIf = 1; } else { var inIf = 2; } if (dup1) { var inIf2 = 1; } var inIf2 = 2;
while (dup1) var loop1 = 1;
const reassigned = 1; reassigned = 2; reassigned++; [reassigned] = [1]; ({a: reassigned} = {}); for (reassigned in ext) {}
function params(a, a, b = c1, c1, {d, e: d}, ...f) { var a; var b = 2; let c1; var f; function d() {} return a + b + d + f; }
function params2(x = inner, y = x, z = () => inner, {w} = inner) { var inner = 1; return x + y + z + w; }
function empty(p = inner3) {} var arrow1 = (q = inner) => q; var arrow2 = (q = body1) => { var body1; return q; };
function args1(arguments) {} function args2() { var arguments = 1; } function args3() { let arguments; } function args4() { function arguments() {} }
function args5() { return arguments; } var args6 = () => arguments; arguments; function eval() {} function eval2(eval) {}
function shadow(v) { { let v = 1; } { var v; } let v; const [v2, ...v3] = v; }
function shadow2(v) { { function v() {} } function v() {} class v {} }
var named = function named2() { named2 = 1; var named2 = 3; named2(); }; var K1 = class K2 { m() { K2 = 1; } };
try { ext(); } catch (e1) { var e1 = 1; let e1 = 2; e1; } try {} catch (e2) { let e2; } try {} catch ({e3, e3: e4}) { var e4; }
try {} catch (e5) {} try {} catch (e5) { e5(); }
for (let i of i) {} for (const i2 in i2) { i2 = 1; } for (let i3 = 0, j3 = i3; i3 < 3; i3++) { let i3 = 4; } for (var i4 of i4) {}
for (let i5 = 0; i5 < 1; i5++) { var i5 = 2; } for (let i6 in ext) var i6;
switch (dup1) { case 1: let s1 = 1; break; case 2: let s1 = 2; s1; break; default: s2; let s2; } s1;
hoisted(); function hoisted() { return insideHoisted; } let insideHoisted = 1; hoisted;
{ blockFn(); function blockFn() { blockFn = 1; } } blockFn(); { function twice2() {} function twice2() {} }
function unused() { var u1 = 1; let u2; u2 = 2; const u3 = 3, [u4] = [4], {u5} = {}; var u6; var u7 = 1; u7++; var u8 = 1; f1(u8++); var u9 = 0; u9 += 1; f1(u9 -= 1); for (var u10 in ext) {} for (let u11 of []) {} }
function f1(a) { /** @typedef {string} */ let U; let g = function() { g = 2; }; var later2 = 1; { later2 = 3; } u99 = 1; var u99 = 1; return; }
function f2() { u100; hoist2(); var u100 = 1; function hoist2() { u100 = 3; u101 = 4; } const u101 = 5; const u101 = 6; }
label: function labeled() {} label2: var labelVar = 1; lab3: { labeled(); let labeled = 3; }
class Fields { a = lateField; static b = lateField; [lateField] = 1; static { lateField; var st = 1; let st2; st2 = 3; } static [lateField] = lateField; }
let lateField = 1; class Self extends Self {} class Self2 { static x = Self2; [Self2]() {} } var {po = po2, ...po2} = po;
var {[computed]: computed} = {}; [computed, computed = 1] = []; (function() { return this; })(); goog.provide('ns.a'); ns.a = 1; goog.x; var goog = goog || {};
for (;;) { var inLoop = 1; class InLoop { static { let inStatic = 1; } } } do var doVar = 1; while (doVar);
with (ext) { var w1 = 1; } var a1 = b1, b1 = a1; delete b1; delete undeclaredDelete; delete (b1); delete b1.x;
(function() { new.target; })(); (undeclaredOpt)?.x?.[undeclaredIndex]; `${undeclaredTemplate}`; undeclaredTag`x`;
if (dup1) function fnInIf() {} if (dup1) {} else function fnInElse() {} if (dup1) { function fnInBlock() {} }
