'use strict'; "use strict"
'other'; ('use strict');
for (;;) { break }
for ( /* a */ ; /* b */ ; /* c */ ) ;
for (var i = 0, j; i < 3; i++) x: for (let k in j) { if (k) continue x; else break x }
for (a.b in c) ; for ([a, b] of c); for ({a, b: c.d} of e) {}
for ((a) of b); for ((a.b) in c) d
for (const [x, , y = 2, ...z] of w) f(x), g(y), h(z);
do x++; while (x < 3) y--
do { } while (0);
while (1) if (a) b; else if (c) d; else { e }
with (a) b;
switch (a) { case 1: case 2: b; break; default /* z */ : c; d }
switch (a) {}
try { a } catch { b } finally { c }
try { a } finally /* x */ { b }
try { a } /* y */ finally { b }
try { a } catch ({message, x: [y]}) { b }
l1: l2: a;
debugger
;;
var a = 1
let b
const {c, d: e, [f]: g, h = 1, i: j = 2, 'k': l, 3: m, ...n} = o, p = 3
var q = 'a\
b\x41\u0042\u{43}\101\0\'\"\/', r = "\u2028é😀\ud800", é = '😀', s = é
if (a) function ff() {}
throw new Error
