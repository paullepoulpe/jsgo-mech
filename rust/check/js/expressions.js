#!/usr/bin/env node
a?.b.c?.[d].e?.(f)(g); (a?.b).c; a?.b(1,)(2); a.b?.c; new a; new a.b(1,); new (a())(b); new new a()();
(0, a.b)(); (0, eval)('x'); eval('y'); (a, b)(); (1, 2, a.b)();
`a`; ``; `a${b}c${`d${e}`}f`; `a\n\`$ \${ ${ {a: 1}.a } `; f`a${b}\unicode`; a.b`x`; (a)`y`; `a` + b; -`b`; `a`.b; `x` ? `y` : `z`;
a = b = c; (a) = 1; (a.b) = 2; ((a)) += 3; [a, , b.c, [d], {e}, f = 1, ...g] = h; [(a), (b.c) = 1] = d; ({a, b = 1, c: (d), 'e': f.g = 2, [h]: i, ...(j)} = k);
++a; a--; ++(a); (a.b)--; -a; +a; !a; ~a; typeof a; void 0; delete a.b; - -a; a ** b ** c; (-a) ** b;
a + b * c - d / e % f << 1 >> 2 >>> 3 & 4 | 5 ^ 6 && 7 || 8; a ?? b ?? c; a in b; a instanceof b; a < b > c <= d >= e == f != g === h !== i;
a &&= b; a ||= c; a ??= d; a **= 2; a <<= 1; a >>= 1; a >>>= 1; a &= 1; a |= 1; a ^= 1; a %= 1; a /= 1; a *= 1; a -= 1;
a ? b : c ? d : e; a, b, c, d; (a, b), c;
[]; [,]; [a,]; [a,,]; [, a, , b]; [...a, ...b]; [a, b, ];
0; 1.50; .5; 5.; 0x1F; 0b101; 0o17; 1e21; 1e-7; 1_000.5; 0xFFFFFFFFFFFFFFFFFF; 10n; 0x1Fn; 123456789012345678901234567890n;
/a/; /a\/b[/]\d\q\-/gi; /\u{61}/u; a / b / c;
x = {a, b: 1, 'c': 2, 3: 4, 1.50: 5, 1e21: 6, [d]: 7, .5e-7: 8, 1n: 9, if: 10, ...e, get f() { return 1 }, set f(v) {}, get 'g'() {}, get [h]() {}, set [h](v,) {}, set 5(w) {},};
x = {a() {}, *b() { yield; yield* a; yield b }, async c() { await d }, async *e() {}, [f]() {}, *[g]() {}, async [h]() {}, 'i'() {}, async 'j'() {}, 7() {}, get: 1, set: 2, async: 3, static: 4, get() {}, set() {}, async() {}, *'k'() {}};
x => x; (x) => { 'use strict'; return x }; (x, y = 1, {z}, [w], ...v) => ({}); async x => x; async (x, y,) => await y; () => (a, b); async () => {}; (a,) => b; (a /* , */) => b;
function f(a, b = 1, {c, d: [e]}, ...g) { "use strict"; 'x'; return }
function* g(a,) { const x = yield a; return x }
async function h() { for await (const a of b) c; for await (d of e) ; return }
async function* i() {}
x = function() {}; x = function y() {}; x = async function() {}; x = function* () {}; x = async function* z() { yield };
x = function() { return new.target }; this; null; true; false; super_;
