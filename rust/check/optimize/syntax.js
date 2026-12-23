/** @fileoverview @suppress {checkTypes,uselessCode,suspiciousCode,missingProperties,const,strictPrimitiveOperators,strictMissingProperties} */
/** @noinline */ function syntaxUse(...all) { window['used2'] = all; return all[0]; }
/** @noinline */ function syntaxCalls(/** ? */ x, /** ? */ y) {
  syntaxUse(new Object(), new Array(), new Array(0), new Array(5), new Array('a'), new Array(1, 2), new Array(x), new Error('a'), new RegExp('a'), new RegExp(x), new RegExp(), new Date(), new Object(x), Array([1]), Object());
  syntaxUse(Boolean(x), Boolean(x == y), String(1), String(x), String(), String('a', 2), Boolean(), window.Object, window.Math.abs(x), new window.Error(), window.Object(x), window.foo);
  syntaxUse(undefined, void 0, x === undefined);
  goog.bind(function() { return this; }, x)(y);
  goog.bind(syntaxUse, null, 1, x)(y);
  goog.partial(syntaxUse, 1, 2)(3);
  (function() { return x; }).bind()(1);
  (function() { return this.a; }).bind(x, 1)(2);
  (function(a) { return a; }).bind(undefined, 1)(2);
  Function.prototype.bind.call(syntaxUse, x, 1)(2);
  goog.bind(syntaxUse, y)();
  x.bind(y)(1);
  syntaxUse(1), syntaxUse(2), (syntaxUse(3), syntaxUse(4));
  (syntaxUse(1), syntaxUse(2)), syntaxUse(3);
}
/** @noinline */ function syntaxReturn(x, y) {
  if (x) { return undefined; }
  if (y) { return void 0; }
  return void syntaxUse(1);
}
/** @noinline */ function syntaxExits(x, y, z) {
  if (x) { syntaxUse(1); return; }
  syntaxUse(2);
  if (y) { syntaxUse(3); } else { syntaxUse(4); return; }
  syntaxUse(5);
  function inner() { return syntaxUse(inner); }
  try { if (z) { syntaxUse(6); return; } syntaxUse(7); } catch (e) { syntaxUse(e); return; } finally { syntaxUse(8); }
}
/** @noinline */ function syntaxLoops(x, y) {
  for (var i = 0; i < x; i++) { if (y) { syntaxUse(1); continue; } syntaxUse(2); }
  while (x) { if (y) { continue; } else { syntaxUse(3); } syntaxUse(4); continue; }
  do { if (y) { syntaxUse(5); continue; } syntaxUse(6); } while (x);
  do { if (y) { syntaxUse(5); break; } syntaxUse(6); } while (false);
  for (var k in x) { if (k) { syntaxUse(k); continue; } y(); }
  out: { if (x) { syntaxUse(7); break out; } syntaxUse(8); }
  out2: for (;;) { if (x) { break out2; } if (y) { continue out2; } syntaxUse(9); }
  switch (x) {
    case 1: if (y) { syntaxUse(1); break; } syntaxUse(2); break;
    case 2: if (y) { syntaxUse(3); break; } syntaxUse(4);
    case 3: syntaxUse(5); break;
    default: if (y) { break; } syntaxUse(6); break;
  }
  for (;;) { switch (x) { case 1: if (y) { continue; } syntaxUse(1); break; case 2: continue; } syntaxUse(2); if (y) { return; } }
}
/** @noinline */ function syntaxBreaks(x, y) {
  while (x) { if (y) { return; } syntaxUse(1); }
}
/** @noinline */ function syntaxBreaks2(x, y) {
  while (x) { if (y) { return 1; } syntaxUse(1); }
  return 1;
}
/** @noinline */ function syntaxBreaks3(x, y) {
  while (x) { try { if (y) { return x; } syntaxUse(1); } finally { syntaxUse(2); } }
  return x;
}
/** @noinline */ function syntaxBreaks4(x, y) {
  switch (x) { case 1: if (y) { return y; } return x; case 2: throw Error('a'); }
  throw Error('a');
}
/** @noinline */ function syntaxBreaks5(x, y) {
  if (x) { syntaxUse(1); return y; }
  if (y) { syntaxUse(2); return x; }
  return x;
}
/** @noinline */ function syntaxIfs(x, y, z) {
  var a, b;
  if (x) { syntaxUse(1); }
  if (!x) { syntaxUse(1); }
  if (x) { a = 1; } else { a = 2; }
  if (x) { a = 1; } else { b = 2; }
  if (x) { syntaxUse(1); } else { syntaxUse(2); }
  if (!x) { syntaxUse(1); syntaxUse(2); } else { syntaxUse(3); syntaxUse(4); }
  if (x) { if (y) { syntaxUse(1); syntaxUse(5); } }
  if (x) { if (y) { syntaxUse(1); syntaxUse(5); } else { syntaxUse(1); } }
  if (x || y) { if (z || a) { syntaxUse(1); syntaxUse(5); } }
  if (x) { syntaxUse(1); a(); } else { syntaxUse(2); a(); }
  if (x) { y.a = 1; }
  if (x) { y.a(z); }
  if (x) { y.onclick(); }
  if (x) { y[z](); }
  if (x || y) { a = z; }
  if (x) { var c = 1; } else { c = 2; }
  if (x) { d = 1; } else { var d = 2; }
  if (x) { y.a = 1; } else { y.a = 2; }
  if (syntaxUse(x)) { y.a = 1; } else { y.a = 2; }
  if (x) { a += 1; } else { a += 2; }
  if (syntaxUse(x)) { a += 1; } else { a += 2; }
  if (!x) { if (y) { syntaxUse(1); syntaxUse(2); } } else { syntaxUse(3); syntaxUse(4); }
  if (!x) { syntaxUse(3); syntaxUse(4); } else { for (;;) { if (y) { syntaxUse(1); syntaxUse(2); } } }
  return [a, b, c, d];
}
/** @noinline */ function syntaxReturns(x, y, z) {
  if (x) { return 1; }
  if (y) { return 1; }
  if (z) { syntaxUse(1); } else { return 1; }
  if (z) { return 2; }
  return 3;
}
/** @noinline */ function syntaxReturns2(x, y, z) {
  if (x) { return; }
  if (y) { syntaxUse(1); } else { return; }
  if (x) { throw x; } else { syntaxUse(2); }
  if (z) { return 2; } else { return 3; }
}
/** @noinline */ function syntaxReturns3(x) { if (x) { return; } return 3; }
/** @noinline */ function syntaxConditions(/** ? */ x, /** ? */ y, /** ? */ z) {
  if (!(x && y)) { syntaxUse(1); syntaxUse(2); }
  if (!(!x || !y)) { syntaxUse(1); syntaxUse(2); }
  if (!x && !y) { syntaxUse(1); syntaxUse(2); }
  if (!x && !y) { syntaxUse(1); }
  if (!x && !y && z != 1) { syntaxUse(1); }
  if (!(x == 1)) { syntaxUse(1); }
  if (!(x > 1)) { syntaxUse(1); }
  if (!(x === 1 && !y)) { syntaxUse(1); }
  if (x ? !y : !z) { syntaxUse(1); }
  if (!(x ? y : !z)) { syntaxUse(1); }
  if (!(x, !y)) { syntaxUse(1); }
  if (!!x) { syntaxUse(1); }
  if (x ? true : false) { syntaxUse(1); }
  if (x ? false : true) { syntaxUse(1); }
  if (x ? true : y) { syntaxUse(1); }
  if (x ? y : false) { syntaxUse(1); }
  if (x ? x : y) { syntaxUse(1); }
  if (x && true) { syntaxUse(1); }
  if (x || true) { syntaxUse(1); }
  if (syntaxUse(x) || true) { syntaxUse(1); }
  if (syntaxUse(x) && false) { syntaxUse(1); }
  if (x || 'a' || y) { syntaxUse(1); }
  while (!(x && !y)) { x = syntaxUse(2); }
  do { x = syntaxUse(3); } while (!(!x && !y));
  for (; !(!x || !y);) { x = syntaxUse(4); }
  for (; x || 0;) { x = syntaxUse(4); }
  syntaxUse(x ? true : false, x == 1 ? true : false, x ? false : true, x == 1 ? false : true, !x ? y : z, !x && !y ? 1 : 2, x != 1 ? y : z, x ? 1 : 0);
  syntaxUse(!(x == y), !(x != y), !(x === y), !!(x == y), !(x < y), !(!x && !y), !(!x || y), !(x && y), !!x);
  x && syntaxUse(1); !x && syntaxUse(1); x || syntaxUse(1); !x || syntaxUse(2); !x && !y || syntaxUse(3); (!x || !y) && syntaxUse(4); x ? syntaxUse(1) : syntaxUse(2); !x ? syntaxUse(1) : syntaxUse(2);
}
/** @noinline */ function syntaxCollect(x) {
  var a = {}; a.x = 1; a['y'] = x; a[3] = 2; a.x = 4; a.f = function() { return a; }; a.b = a.x; a.c = 1;
  var b = []; b[0] = 1; b[2] = x; b[9] = 1; b[1] = 2; b.x = 1;
  var c = [1]; c[0] = 2; c[1] = syntaxUse(c); c[2] = 3;
  var d; d = {a: x}; d.a = 5; d.e = 'a'; d[x] = 1; d.g = 5;
  var e = {get a() { return 1; }}; e.a = 1; e.b = 2;
  var f = {}; f.a = Infinity; f.b = [x]; f.c = {a: 1}; f.d = 'a' + 1; f.b = 7;
  return [a, b, c, d, e, f];
}
/** @noinline */ function syntaxSplit(x, y) {
  var a = {b: 1, 'c-d': x, e: function() { return y; }};
  syntaxUse(a.b, a.e);
  a.b = 2;
  a = {b: 3};
  syntaxUse(a.b, a.e, a.x);
  var c = {b: x}; c.d = c.b; syntaxUse(c.b, c.d);
  var d; if (x) { d = {b: x}; } else { d = {c: y}; } syntaxUse(d.b, d.c);
  var e = {b: x}; e.f(); syntaxUse(e.b);
  var g = {b: x}; delete g.b;
  var h = {}; h = {}; syntaxUse(x);
  var i = {b: 1}; i = {b: i.b}; syntaxUse(i.b);
  for (var j = {b: 1}; j.b < 5; j.b++) { syntaxUse(j.b); }
  var k = {b: 1}, l = {c: k.b}; syntaxUse(l.c, k.b); k.b++; l.c += 2; syntaxUse(l.c, k.b);
  var m = x && (m = {a: 1}); syntaxUse(m.a);
}
syntaxCalls(window['x'], window['y']); syntaxCalls(1, 2);
for (const syntaxF of [syntaxReturn, syntaxExits, syntaxLoops, syntaxBreaks, syntaxBreaks2, syntaxBreaks3, syntaxBreaks4, syntaxBreaks5, syntaxIfs, syntaxReturns, syntaxReturns2, syntaxReturns3, syntaxConditions, syntaxCollect, syntaxSplit]) { window['f'] = syntaxF; }
