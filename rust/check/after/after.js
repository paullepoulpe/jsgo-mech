/** @constructor */
function AfterClass() {
  /** @type {number} */
  this.x = 1;
}
/** @return {number} */
AfterClass.prototype.missing = function() { if (this.x) return 1; };
/** @return {number} */
AfterClass.prototype.fine = function() { if (this.x) return 1; else return 2; };
/** @return {number} */
AfterClass.prototype.empty = function() {};
/** @return {number} */
AfterClass.prototype.straight = function() { var a = 1; a++; };
/** @return {number} */
AfterClass.prototype.throws = function() { throw 1; };
/** @return {undefined} */
AfterClass.prototype.nothing = function() { this.x; };
/** @return {number|undefined} */
AfterClass.prototype.maybe = function() { this.x; };
/** @return {*} */
AfterClass.prototype.any = function() { this.x; };
/** @return {string} */
function afterLoop() { while (true) { if (afterLoop()) return ''; } }
/** @return {string} */
function afterLoop2() { while (true) { if (afterLoop()) break; } }
/** @return {string} */
function afterLoop3() { for (;;) { } }
/** @return {string} */
function afterLoop4(x) { for (var i = 0; i < x; i++) { return ''; } }
/** @return {string} */
function afterLoop5(x) { do { return ''; } while (x); }
/** @return {string} */
function afterTry() { try { return afterTry(); } catch (e) { } }
/** @return {string} */
function afterFinally() { try { afterTry(); } finally { return ''; } }
/** @return {string} */
function afterFinally2() { try { return ''; } finally { afterTry(); } }
/** @return {string} */
function afterFinally3(x) { try { if (x) return ''; } finally { while (x) { afterTry(); } } }
/** @return {string} */
function afterSwitch(x) { switch (x) { case 1: return ''; case 2: throw 1; } }
/** @return {string} */
function afterSwitch2(x) { switch (x) { case 1: return ''; default: throw 1; } }
/** @return {string} */
function afterFail(x) { if (x) { return ''; } goog.asserts.fail('no'); }
/** @return {string} */
function afterFail2(x) { if (x) { return ''; } goog.asserts.fail; }
/** @return {string} */
function afterFail3() { goog.asserts.fail('no'); }
/** @return {!Promise<number>} */
async function afterAsync(x) { if (x) return 1; }
/** @return {!Promise<undefined>} */
async function afterAsync2(x) { await x; }
/** @return {!Generator<number, string, number>} */
function* afterGenerator(x) { yield 1; }
/** @return {!Generator<number>} */
function* afterGenerator2(x) { yield 1; }
/** @type {function(number): number} */
var afterArrow = (x) => { if (x) return 1; };
/** @type {function(number): number} */
var afterArrow2 = (x) => x;
class AfterEs6 {
  constructor() { this.y = 1; }
  /** @return {number} */
  method() { if (this.y) { return 1; } }
  /** @return {number} */
  get getter() { for (;;) { return 1; } }
}

function dead1() { return; dead1(); dead1(); }
function dead2(x) { if (x) { return; dead1(); } else { throw 1; dead2(); } dead1(); }
function dead3(x) { while (true) { x++; } dead1(); }
function dead4(x) { for (;;) { x++; } }
function dead5(x) { for (var i = 0; false; i++) { x++; } dead1(); }
function dead6(x) { if (false) dead1(); else dead2(); if (!0) { dead1(); } else dead2(1); }
function dead7(x) { switch (x) { case 1: return 1; break; case 2: return 2; dead1(); default: x++; break; dead1(); } }
function dead8(x) { return function() { return 1; dead1(); }; function hoisted() { return; hoisted(); } }
function dead9(x) { return 1; if (x) { dead1(); } else { var f = function() { return 1; dead1(); }; } while (x) { x--; } }
function dead10(x) { try { return 1; } catch (e) { return 2; } finally { x++; } dead1(); }
function dead11(x) { lab: { break lab; dead1(); } while (x) { continue; dead1(); } }
function dead12(x) { do { x++; continue; } while (true); dead1(); }
function dead13(x) { return 1; ; }
function dead14(x) { throw x; function f() {} var y; }
function dead15(x) { while (0) { dead1(); } while ('') { dead1(); } while (1) { dead1(); break; } dead1(); }
function dead16(x) { if (void 0) dead1(); if (null) dead1(); if (NaN) dead1(); if (undefined) dead1(); if (Infinity) dead1(); else dead2(); }
function dead17(x) { if (-0) dead1(); if (+'0x10') dead1(); else dead2(); if (~-1) dead1(); if (`a`) dead1(); else dead2(); if (``) dead1(); if (`${x}`) dead1(); }
function dead18(x) { if (+[]) dead1(); if (+[5]) dead1(); else dead2(); if (+{}) dead1(); if (-'infinity') dead1(); if (+' 12 ') dead1(); else dead2(); }
function dead19(x) { if (x && false) dead1(); if (x || true) dead1(); else dead2(); if (x ? 1 : 2) dead1(); else dead2(); if (x = 0) dead1(); if (x, 1) dead1(); else dead2(); }
function dead20(x) { if (1 ?? x) dead1(); else dead2(); if (null ?? 0) dead1(); if (-(-0)) dead1(); if (/a/) dead1(); else dead2(); }
function dead21(x) { for (var a in x) { break; x++; } for (var b of x) { return; } dead1(); }
class DeadStatic { static { dead1(); if (dead1()) { throw 1; dead2(); } } }

/** @param {number} n @param {string} s @param {!Array} o @param {null} u @param {*} any @param {{a: number}|undefined} opt */
function suspicious(n, s, o, u, any, opt) {
  if (n);
  if (n) {} else;
  if (n) n++; else ;
  while (n);
  for (;n;);
  for (var a in o);
  for (var b of o);
  for (;n;) {}
  do; while (n);
  if (n == NaN) n++;
  if (NaN !== n) n++;
  if (NaN < Number.NaN) n++;
  if (n >= 0/0) n++;
  if (n & NaN) n++;
  'a' in 'b'; 'a' in o; 'a' in n + o; 'a' in (n, 1); !n in o; !(n in o);
  1 instanceof Array; o instanceof Array; (n + s) instanceof Array; typeof n instanceof Array; (n ? 1 : 'a') instanceof Array; (n && 1) instanceof Array;
  o && n; o || n; u && n; u || n; any && n; opt && n; opt.a || n; n && s;
  [] || n; ({}), (function() {}) && n; !o || n; !!o && n; void 0 || n; (n = 0) || s; (n, []) && s; new Array || n; (class {}) && n;
  (n ? [] : {}) && s; (n ? [] : 0) && s; (o && []) || s; (o || null) && s; suspicious() || n; 'x' || n; NaN || n; undefined && n; (n || 'a') && s; (n && false) || s;
  o?.a.b; (o?.a).b; (o?.a)[0]; (o?.a)(); (o?.[0]).b; (o?.()).b; (o?.a)?.b; o[o?.a]; o(o?.a);
  switch (n) { case 1: case 2: case 1.0: break; case 1: break; case '1': case n: case n: case n + 1: case n+1: case -1: case -1: default: case 'n': }
  switch (n) { case 1: case 1: case /** @type {?} */ (1): case /** @type {number} */ (n): case n: }
  switch (n) { default: }
  switch (s) { case 'a': case "a": case "b": case `a`: case `a`: case o.a: case o.a: case o['a']: }
}

function this1() { this.a = 1; return this; }
/** @constructor */ function this2() { this.a = 1; }
/** @this {Object} */ function this3() { this.a = 1; }
/** @type {function(this:Object)} */ var this4 = function() { this.a = 1; };
/** @type {function()} */ var this5 = function() { this.a = 1; this[0]; this; };
var this6 = { m: function() { this.a; }, n() { this.a; }, get x() { return this.a; }, f: () => this.a };
AfterClass.prototype.this7 = function() { this.a; (() => this.a)(); function inner() { this.a; } };
AfterClass.this8 = function() { this.a; };
AfterClass.prototype = { a: function() { this.a; }, b: this.a };
AfterClass.prototype.this9.b = function() { this.a; };
(function() { this.a; })();
suspicious(function() { this.a; });
/** @override */ AfterClass.this10 = function() { this.a; };
this.this11 = 1;
this11[this] = 1;
this11.a[(this, 1)].b = this;
class This12 { static x = this.a; static { this.a; } constructor() { this.a; } }
/** @lends {AfterClass.prototype} */ ({ q: function() { this.a; } });
var this13 = /** @lends {AfterClass.prototype} */ ({ q: function() { this.a; }, r: function() { this.b; } });
var this14 = /** @lends {AfterClass} */ ({ q: function() { this.a; } });
if (this11) { function this15() { this.a; } }
let this16 = async function() { this.a; };

/** @const */ var CONST1 = 1;
CONST1 = 2;
CONST1++;
--CONST1;
CONST1 += 2;
CONST1 ||= 2;
/** @const */ var CONST2;
CONST2 = 1;
CONST2 = 2;
/** @const */ var CONST3 = 1;
var CONST3 = 2;
/** @const @suppress {duplicate} */ var CONST3 = 3;
/** @final */ let const4 = 1;
const4 = 2;
/** @suppress {const} */ const4 = 3;
/** @suppress {const} */ function constSuppressed() { const4 = 3; }
/** @define {boolean} */ var CONST5 = false;
CONST5 = true;
function const6(/** @const */ p, q) { p = 1; p = 2; q = 1; const r = 1; { let r = 2; r = 3; } for (const s of q) { s++; } }
/** @param {number} p
 * @const */
function const7(p) { p = 1; }
const7 = 1;
const {const8, const9: [const10]} = this14;
const8 = 1; const10 = 1;
[const8] = this14;
for (const const11 = 0; ;) { const11 = 2; break; }
window = 1;
/** @const */ var undeclared1 = 1, undeclared2 = 2;
undeclared1 = 3; undeclared2 = 3;
