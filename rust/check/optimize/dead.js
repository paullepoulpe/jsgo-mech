/** @fileoverview PeepholeRemoveDeadCode. */
goog.provide('test.dead');

/** @noinline */ function f() { window['f'] = 1; return Math.random() > 0.5; }
/** @noinline */ function g(x) { window['g'] = x; return x; }

test.dead.labels = function(x) {
  a: ;
  b: {}
  c: { break c; }
  d: e: { break e; }
  h: for (;;) { break h; }
  i: { if (x) break i; g(x); }
  j: k: { }
  l: while (false) { g(1); }
  m: for (var q = 1; x; ) { for (;;) { continue m; } }
  return q;
};
test.dead.tries = function(x) {
  try { } catch (e) { var v1 = g(e); }
  try { } finally { g(1); }
  try { g(2); } finally { }
  try { g(3); } catch (e) { }
  try { } catch (e) { var v2 = 3; } finally { g(4); }
  try { x = x; } catch (e) { g(5); }
  return [v1, v2];
};
test.dead.unused = function(x, y) {
  x; x + y; x.a; x[y]; !x; typeof x; [x, y]; [f(), g(1)]; ({a: 1}); ({a: f(), b: g(2)});
  x ? f() : 1; x ? 1 : f(); x ? 1 : 2; f() ? 1 : 2; x && f(); x || 1; f() && 1; x && (y || 1);
  (x, y); (f(), y); (x, f()); (f(), 1, g(1), 2);
  f() + g(1); f() == g(1) ? x : y; -f(); void f(); new Date; new Array(f()); new f; (function() { f(); });
  x = x; x.a = x.a; (x ? f() : g(1)) || y; x && y && f() && 1; x ? y ? f() : 1 : 2;
  Math.max(1, 2); Math.max(1, f()); 'a'.replace('b', 'c'); x.toString(); delete x.a; `a${f()}`; /a/.test(x);
  x++; y--; x += 1; (function() { f(); })(); [...x]; 1; 'a'; null; void 0;
  var z = (1, x), z2 = (f(), x);
  return (x, 2);
};
test.dead.ifs = function(x, y) {
  if (x) {} else { f(); }
  if (x) { f(); } else {}
  if (x) {}
  if (f()) {}
  if (true) { var a = 1; } else { var b = 2; }
  if (false) { var c = 3; g(1); }
  if (0) g(2); else g(3);
  if (f() && false) { g(4); }
  if (f() || true) { g(5); }
  if (f(), 0) { g(6); } else { g(7); }
  if (f(), 'a') { g(8); }
  if (!f() && 0) g(9);
  l: if (x) { } 
  if (x) { y = 1 } else if (y) { } 
  if (`a`) g(10);
  if (-1) g(11); if (-0) g(12); if (~-1) g(13); if (NaN) g(14); if (undefined) g(15); if (Infinity) g(16);
  if ([]) g(20); if ({}) g(21); if (/a/) g(22); if (new f) g(23);
  if (x ? 1 : 2) g(24); if (x || 1) g(25); if (x && 0) g(26); if (y = 0) g(27); if ('') g(28);
  if (function() {}) g(29);
  if (+'0x10') g(30); if (+' ') g(31); if (-'a') g(32); if (+[]) g(33); if (+[1, 2]) g(34); if (+{}) g(35);
  return [a, b, c];
};
test.dead.hooks = function(x, y) {
  return [true ? x : y, false ? x : y, f() || true ? x : y, x ? y : y, x ? y.a : y.a, x ? y + 1 : y + 2, f() ? x : x,
      (f(), 0) ? g(1) : g(2), x ? f() : f(), x ? -1 : -1, x ? {a: 1} : {a: 1}, x ? 'a' : 'a', x ? function() {} : function() {}];
};
test.dead.loops = function(x) {
  for (x + 1; x; x + 2) f();
  for (f() + 1; x; x + f()) f();
  for (; false; ) { var a = 1; }
  for (var b = 1; false; ) { f(); }
  for (; f() && false; ) { var c = 1; }
  l: for (; f() && false; ) { }
  l2: l3: for (; false; ) { }
  for (; true; ) { if (x) break; }
  for (; 1; ) { if (x) break; }
  while (true) { if (x) break; }
  while (false) f();
  do { f(); } while (false);
  do { f(); } while (f() && 0);
  do { if (x) break; } while (false);
  do { if (x) continue; } while (false);
  do { for (;;) { if (x) break; else continue; } } while (false);
  do { switch (x) { case 1: break; } } while (false);
  do { switch (x) { case 1: continue; } } while (false);
  m: do { f(); } while (false);
  do { } while (f());
  do { x; } while (g(x));
  do ; while (g(x));
  return [a, b, c];
};
test.dead.switches = function(x) {
  switch (x) { }
  switch (f()) { }
  switch (x) { default: f(); }
  switch (f()) { default: f(); break; }
  switch (f()) { default: if (x) break; f(); }
  switch (x) { case 1: break; case 2: break; }
  switch (x) { case 1: case 2: f(); break; case 3: }
  switch (x) { case 1: f(); break; case 2: default: }
  switch (x) { case 1: f(); break; case 2: default: g(1); }
  switch (x) { case 1: f(); case 2: default: break; }
  switch (x) { default: break; case 1: f(); }
  switch (x) { case f(): break; default: }
  switch (x) { case 1: var a = 1; break; case 2: var a1; break; }
  switch (1) { case 1: f(); break; case 2: g(1); }
  switch (1) { case 0: f(); break; case 1: g(1); case 2: g(2); var b = 1; break; case 3: g(3); }
  switch ('a') { case 'b': f(); break; case 'a': if (x) break; g(1); }
  switch ('a') { case 'b': f(); break; default: g(2); }
  switch (null) { case undefined: f(); break; case null: g(1); return 1; case 1: }
  switch (NaN) { case NaN: f(); break; case 1: g(2); }
  switch (1) { case x: f(); break; case 1: g(3); }
  switch (true) { case x > 1: f(); break; case x > 0: g(1); break; case false: g(9); }
  switch (typeof x) { case 'a': case 'b': break; case 'c': return 1; }
  switch (-1) { case -1: g(4); break; case 1: g(5); }
  switch (-0) { case 0: g(6); }
  switch (`a`) { case 'a': g(7); }
  l: switch (x) { case 1: break l; case 2: f(); }
  switch (x) { case 1: if (x) { break; } case 2: { break; } }
  switch (x) { case 1: throw 1; case 2: return 2; default: return 3; }
  g(100);
  return [a, a1, b];
};
test.dead.after = function(x) {
  if (x == 1) { return 1; f(); var a = 1; function h1() { return a; } g(1); }
  if (x == 2) { throw 1; for (var b = 1, b2 = 2; ; ) {} g(h1()); }
  for (;;) { if (x == 3) { break; g(1); } if (x == 4) { continue; g(1); } if (x) return; }
  if (x == 5) { try { return 1; } catch (e) { return 2; } g(2); }
  if (x == 6) { try { return 1; } catch (e) { g(1); } g(3); }
  if (x == 7) { try { g(1); } finally { return 2; } g(4); }
  if (x == 8) { switch (x) { case 1: return 1; case 2: case 3: g(1); return 2; default: throw 1; } g(5); }
  if (x == 9) { switch (x) { case 1: return 1; case 2: return 2; } g(6); }
  function h1() { return b2; }
  return [a, b, h1()];
  var c = 1;
  function h2() { return c; }
};
test.dead.assigned = function(x, y) {
  var a = 1; if (a) f();
  y = null; if (y) f(); else g(1);
  var b = x; if (b) f();
  x = {}; x && f();
  x = 0; x ? f() : g(2);
  x = ''; x || g(3);
  var c = 'a'; c && g(4);
  x = -y; if (x) f();
  x = [y]; if (x) f(); else g(5);
  g(x);
  return [a, b, c, y];
};
test.dead.blocks = function(x) {
  { } { f(); } { { g(1); } } ;;
  if (x) { { f(); } } 
  while (x) { { x = f(); } }
  { let y = f(); g(y); }
  { const z = f(); { let z1 = z; g(z1); } }
};
window['x'] = test.dead;
if (window['y']) { g(1); } else { }
{ var top1 = f(); }
if (false) { var top2 = 1; }
g(top1); g(top2);
