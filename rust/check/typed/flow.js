/** @fileoverview What the inference does with control flow, templates and rare nodes. */
/** @record */
function Shape() {}
/** @type {string|undefined} */
Shape.prototype.label;
/** @type {function(number): string} */
Shape.prototype.draw;

/** @constructor @template T @param {T} v */
function Box(v) {
  /** @type {T} */
  this.v = v;
}
/** @return {T} */
Box.prototype.get = function() { return this.v; };
/** @param {function(T): U} f @return {!Box<U>} @template U */
Box.prototype.map = function(f) { return new Box(f(this.v)); };
/** @param {T} a @param {...T} b @return {T} */
Box.prototype.pick = function(a, b) { return a; };

function dead(a) {
  var x = 1;
  return x;
  x = 'dead';
  var y = x;
  while (true) { y = x; }
  return y;
}
function endless() {
  for (;;) {
    var q = 1;
    if (q) { continue; }
    q = 'x';
  }
  q = null;
}
/** @param {?Shape|undefined|string|number} s */
function narrow(s) {
  if (typeof s === 'string') { var a = s; } else if (typeof s == 'number') { var b = s; } else if (s) { var c = s.label; } else { var d = s; }
  if (s instanceof Box) { var e = s; }
  if (s == null) { var f = s; return; }
  var g = s;
  switch (typeof s) {
    case 'string': var h = s; break;
    case 'number': var i = s;
    default: var j = s;
  }
  switch (s) {
    case 'a': var k = s; break;
    case 1: var l = s; break;
    case null: var m = s; break;
    default: var n = s;
  }
  if (!s || s === 'x') { var o = s; }
  if (s && s !== 3) { var p = s; }
  var r = s || 1, t = s && 'q', u = s ?? null;
  if (s >= 3) { var v = s; }
  if (s !== s) { var w = s; }
  while (s === undefined) { s = 4; }
  var z = s;
}
/** @param {?Shape} s @param {?Box<string>|undefined} b */
function chain(s, b) {
  var a = s?.label;
  var c = s?.draw(3);
  var d = s?.draw?.(3).length;
  var e = b?.v.length;
  var f = b?.['v'];
  if (s?.label) { var g = s; var g1 = s.label; } else { var h = s; }
  if (b?.get()) { var i = b; }
  if (s?.label === 'x') { var j = s; }
  if (s?.label == null) { var k = s; }
  if (s?.label !== undefined) { var l = s; }
  delete s?.label;
  var m = (b?.map((q) => q.length)).get();
  var n = b?.map((q) => q.length).get();
  return s?.label ?? b?.v;
}
/** @param {?Shape} s @param {*} q @param {string|number|null} u */
function asserts(s, q, u) {
  goog.asserts.assert(s);
  var a = s;
  goog.asserts.assertString(q);
  var b = q;
  var c = goog.asserts.assertNumber(u);
  var c1 = u;
  var d = goog.asserts.assertInstanceof(q, Box);
  var e = goog.asserts.assertObject(q);
  var f = goog.asserts.assertArray(q);
  var g = goog.asserts.assertFunction(q);
  var h = goog.asserts.assertBoolean(q);
  var i = goog.asserts.assertElement(q);
  goog.asserts.assert(typeof u == 'string' && s.label);
  var j = u, k = s.label;
}
/** @param {*} x @param {?Array<string>|string|function()|Object} y */
function kinds(x, y) {
  if (goog.isArray(y)) { var a = y; } else { var b = y; }
  if (goog.isFunction(y)) { var c = y; } else { var d = y; }
  if (goog.isObject(y)) { var e = y; } else { var f = y; }
  if (goog.isDef(y)) { var g = y; }
  if (goog.isDefAndNotNull(y)) { var h = y; }
  if (goog.isNull(y)) { var i = y; }
  if (goog.isString(x)) { var j = x; }
  if (goog.isNumber(x)) { var k = x; }
  if (goog.isBoolean(x)) { var l = x; }
  if (Array.isArray(y)) { var m = y; } else { var n = y; }
  if (typeof y === 'function') { var o = y; }
  if (typeof x === 'object') { var p = x; }
  if (typeof x === 'undefined') { var q = x; }
  if (typeof x === 'symbol') { var r = x; }
  if (typeof x === 'bigint') { var s = x; }
  if (typeof x === 'boolean') { var t = x; } else { var u = x; }
}
/** @param {number} a @param {string} b @param {boolean=} c @return {string} @this {Shape} */
function three(a, b, c) { return b; }
function binds() {
  var a = goog.bind(three, new Box(1));
  var b = goog.bind(three, null, 1);
  var c = three.bind(null, 1, 'b');
  var d = goog.partial(three, 1);
  var e = goog.partial(three, 1, 'b', true);
  var f = three.bind({}, 1)('x');
  var g = (function(x) { return x + 1; }).bind(null, 1);
  var h = three.call(null, 1, 'a');
  var i = three.apply(null, [1, 'a']);
  var j = goog.bind(function(a, b) { return this; }, new Box('s'), 1);
}
/** @param {bigint} a @param {number} b @param {bigint|number} c @param {string} d */
function numbers(a, b, c, d) {
  var e = a + a, f = -a, g = ~a, h = a ** a, i = a << a, j = a++, k = b + b, l = c + c, m = c * c;
  var n = +d, o = d + a, p = -c, q = a >>> a, r = b % 3, s = d + b, t = a + b, u = !a, v = 1n, w = -1n;
  a += a; b -= 1; d += 1; c *= c; b >>>= 1; b **= 2; c &= c;
  var x = a, y = d, z = c;
  a ||= 1n; b &&= 0; d ??= 'x';
  var a1 = [a, b, d], b1 = typeof a, c1 = void a, d1 = a < b, e1 = a in {}, f1 = (a, b);
}
/** @param {!ITemplateArray} s @param {...T} v @return {T} @template T */
function tag(s, v) { return v; }
function templates() {
  var a = tag`x${1}y${2}`;
  var b = tag`x${'s'}`;
  var c = `x${a}y`;
  var d = new Box({a: 1, b: 'x'}).map((x) => x.a).map((y) => [y]);
  var e = new Box(1).map(function(x) { return x ? 'a' : null; }).v;
  var f = new Box(null), g = new Box(undefined), h = new Box([]);
  var i = [1, 2].map((x) => x + 1), j = ['a', 1].filter((x) => x), k = [].concat([1]);
  var l = new Box(1).pick(1, 2, 3);
  var m = Object.assign({}, {a: 1}), n = new Map([[1, 'a']]), o = new Set(['a']);
  for (const [p, q] of n) { var r = p, s = q; }
  for (const t of o) { var u = t; }
  for (const v of 'abc') { var w = v; }
  for (var x in {a: 1}) { var y = x; }
  var [z, a1 = 3, ...b1] = [1, 2, 3];
  var {length: c1, ...d1} = 'abc';
  var {['a' + z]: e1, b: {c: f1} = {c: 4}} = {b: {c: 'x'}};
}
class Fields {
  /** @type {number} */ a = 1;
  b = this.a;
  static c = 'x';
  /** @const */ static d = Fields.c + 1;
  ['e'] = 3;
  static { var inner = this.c; Fields.late = inner; }
  get f() { return this.b; }
  /** @param {string} v */ set g(v) { this.b = v; }
  /** @return {!Fields} */ self() { return this; }
}
class Sub extends Fields {
  constructor() { super(); var a = this; var b = super.self(); var c = new.target; }
  static make() { return new this(); }
  self() { var f = () => super.self(); return super.self(); }
}
function* gen() { var a = yield 1; var b = yield* gen(); return 'x'; }
/** @return {!Generator<number>} */ function* gen2() { var a = yield 1; yield* [1, 2]; }
/** @param {!Promise<string>} p @param {!Array<!Promise<number>>} q */
async function waits(p, q) {
  var a = await p, b = await 1, c = await p.then((x) => x.length), d = await Promise.all(q);
  for await (const e of q) { var f = e; }
  var g = p.then((x) => { throw x; }, (y) => 1), h = Promise.resolve(p), i = p.catch(() => null);
  try { a = await p; } catch (j) { var k = j; a = 1; } finally { var l = a; }
  return a;
}
function jumps(a) {
  var x = 1;
  outer: for (var i = 0; i < 3; i++) {
    for (;;) { x = 'a'; if (a) break outer; if (i) continue outer; x = null; break; }
    x = true;
  }
  var y = x;
  lab: { x = 1; if (a) break lab; x = 'b'; }
  var z = x;
  try { x = 1; if (a) return x; x = 'c'; throw x; } catch { x = null; } finally { var u = x; }
  var v = x;
  do { x = {}; if (a) continue; x = 1; } while (x);
  var w = x;
  try { try { x = 1; a(); } finally { x = 's'; } } catch (e) { var t = x; }
  with (a) { x = 3; }
  if (true) { x = 1; } else { x = 'n'; }
  if (false) { x = 's'; }
  var s = x;
  while (false) { x = 'never'; }
  for (x of [1]) {} for (x in {}) {}
  return a ? x : a ? 1 : (x = null, 'q');
}
function closures() {
  let a; let b = null; var c;
  const f = () => { a = 1; b = 'x'; return c; };
  var d = a, e = b;
  c = 1; f(); var g = c;
  let h = 1; h = 'x'; var i = h;
  { let h = true; var j = h; }
  function inner() { return h; }
  var k = inner(), l = f();
}
/** @type {!Object<string, number>} */ var table = {};
function props(o) {
  var p = {a: 1, 'b': 'x', get c() { return 1; }, ['d']: 2, e() { return this; }, ...table};
  p.f = 3; p.a = 'changed'; p['g'] = 1;
  var a = p.a, b = p.f, c = p.c, d = p.b, e = p.e(), f = table.x, g = table['x'], h = [1][0], i = 'abc'[0];
  o.x = 1; var j = o.x; o.x = 'a'; var k = o.x; if (o.y.z) { var l = o.y.z; }
  if ('q' in o) { var m = o.q; } if ('zz' in p) { var n = p.zz; }
  p = null; var q = p; var r = arguments, s = arguments[0], t = /x/.exec('x');
  if (o.hasOwnProperty('w')) { var v = o.w; }
  return (/** @type {string} */ (o)).length;
}
/** @constructor */ function Old() {}
Old.prototype = {a: 1, /** @return {number} */ b: function() { return this.a; }};
/** @constructor */ function Old2() {}
Old2.prototype = {c: 1};
Old2.prototype = {d: 'x'};
var old = new Old, old2 = new Old2().d, old3 = (new Old).b();
for (var once = 0; once < 2; once++) { class Static { static { let inStatic = 1; var varInStatic = 2; inStatic + varInStatic; } } }
class Static2 { static { let inStatic2 = 1; var varInStatic2 = 2; inStatic2 + varInStatic2; } }
