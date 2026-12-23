x = [5e-324, 1e-323, 1.5e-323, 0.001, 0.0001, 1e-7, 1.25e-5, 1234567.5, 12345678.5, 1e300, 1e21, 1e22, 1000, 1200, 100, 123000, 1000000000001, 281474976710655, 9007199254740993, 9223372036854775807, 9223372036854775808, 18446744073709551616, 1e400, 0.1, 5e-1, 100000000000000000000];
x = [0n, 255n, 1234567890123n, 12345678901234567890n, 340282366920938463463374607431768211455n, 99999999999999999999999999n];
x = {9007199254740991: 1, 9007199254740992: 2, '12': 3, '012': 4, '-1': 5, 'a-b': 6, '': 7, 'é': 8, é: 9, 'x': 10, '99999999999999999999': 1};
x = '</script> </SCRIPT> </ſcrıpt> </style> </STYLE <!-- --> ]]> -> a>b a<b a=b&c \0\1\v\b\f\n\r\t\\ " $ ` \x7f\x80\u2028\u2029 é 😀 \ud800 \udc00\ud800';
x = "'"; x = '"'; x = "''\""; x = '""\''; x = "'\""; x = '';
x = `</script> <!-- --> ]]> a=b&c é \é \
 \u2028 😀 \😀
line ${'a' + `
${b}
`} \\é \n "' $ $$ \$ $`;
x = /[/]</; x = a / /b/; x = a < /b/; x = a</b/.c; x = /é\/<!--]]>"'`$=&/; x = 1 < !--a; x = a-- > b; x = a - -b; x = a - --b; x = a + +b; x = a + ++b; x = a++ + b; x = + +a; x = - -a; x = -(-1); x = - --a; x = !(--a);
a in b; for (var i = (a in b); ;) ; for (var i = function() { return a in b }; ;) ; for (i = () => (a in b); ;) ; for (i = (a in b) ? 1 : 2; ;) ; for (let {a = (b in c)} = d; ;) ; for (i = [a in b]; ;) ; for (i = x => ({a: 1}); ;) ;
if (a) { if (b) c } else d; if (a) while (b) if (c) d; else e; if (a) { for (;;) if (b) c } else d; if (a) { l: if (b) c } else d; if (a) ; else b; if (a) {} else {} if (a) { ; } if (a) { { b } } if (a) { {b; c} } if (a) { let b } if (a) { l: { let b } } if (a) { l: let_ } if (a) { l: { b } } if (a) { l: { b; c } } if (a) do b; while (c); else d
while (a) ; do ; while (a) do { b; c } while (a); for (;;) { function f() {} } for (a in b) { class C {} } for (a of (b, c)) ; for (a of b = c) ; for (a in b, c) ;
({}); ({}).a; ({a} = b); ({a} = b).c; ({}) + 1; ({}, 1); (function() {}); (function() {})(); (function() {}).a; (class {}).a; (class {}); (() => {})(); (() => ({}))(); () => ({}).a; () => ({a} = b); () => ({}, 1); () => { ({}) };
new (a()); new (a().b); new (a.b()); new a.b.c; new (a()()); new (function() { a() }); new (a?.b); new (a?.b()); new (new a); new (new a)(); new (new a().b); new (a, b); new (a = b); new a[b()]; new (class { x() { y() } }); new (() => {});
(a, b) ? c : d; a ? (b, c) : (d, e); (a ? b : c) ? d : e; a ? b : c ? d : e; (a = b) ? c : d; a = b ? c : d; a = (b, c); 
(a && b) ?? c; a ?? (b || c); (a ?? b) || c; a && (b ?? c); (a || b) && c; a || b && c; a || (b || c); (a || b) || c; a + (b + c); (a + b) + c; a - (b - c); a * (b * c); a - b - c; (a, b), (c, d); a, (b, c);
(-a) ** b; (a ** b) ** c; a ** b ** c; -(a ** b); (void a) ** b; (+a) ** b; (await_) ** b; (a++) ** b; a = b = c; a = (b = c); a += b -= c;
(a?.b).c; (a?.b)(); a?.b(); (a?.b)`c`; (a?.[b])[c]; a?.[b][c]; (a?.b)?.c; (0, a?.b)(); (0, a.b)(); (0, a[b])(); (0, eval)(a); eval(a); (0, a.b)`c`; 1..a; 1.5.a; (-1).a; (1).a; 1[a]; delete a.b; delete (a, b); typeof (a, b); typeof typeof a; void 0; !a.b; !(a && b); (!a).b; (a++).b; (a = b).c; (a, b).c; (yield_).c; (x => x).a; (x => x) + 1; a + (x => x); (x => x) ? a : b; a ? x => x : y => y; !(x => x); [x => x]; f(x => x); (x => x)`a`; (x => x) || a; a || (x => x); async x => await x; async () => { (await a).b; await a.b; -(await a); await (a, b); await (a || b); (await a) ** b; await await a; new (await a) };
function* g() { yield; yield a; yield* b; yield a, b; (yield a).b; (yield a) + b; yield a ? b : c; (yield a) ? b : c; a = yield; a = yield b; [yield]; f(yield a, yield b); yield yield a; (yield a) || b; ({...yield a}) }
[...a, ...(b, c)]; [...(a ? b : c)]; [...(a || b)]; [...a = b]; [...x => x]; f(...a, ...(b || c)); ({...a, ...(b || c)}); [a, , b, , ]; [, ]; [, a]; f((a, b), c = d); f(a, );
class A1 extends (a, b) {} class A2 extends (a = b) {} class A3 extends (a ? b : c) {} class A4 extends a.b {} class A5 extends (() => {}) {} class A6 extends (class {}) {} class A7 extends f() { ; a = 1; 'b' = 2; 3 = 4; static c; [d]; static [e] = (f, g); static { h } static {} }
switch (a) { case b: { c } case (d, e): f; g; default: h; break } switch ((a, b)) {} l1: for (;;) { continue l1 } l2: { break l2 } l3: ; throw a, b; 
function f1() { return } function f2() { return a, b } function f3() { return function() {} } function f4() { return /a/ } function f5() { return 'a' } function f6() { return -a } function f7() { return [a] } function f8() { return `a` }
var a1 = (b, c), d1 = e => e, {f9, g9: h9 = (i, j)} = (k, l), [m9 = 1] = n; let l9; const c9 = 1; try { a } catch { } try { } catch (e) { b } finally { } debugger; with (a) b; import('a').then(b); import((a, b)); async function* q9() { for await (const x of (a, b)) ; }
