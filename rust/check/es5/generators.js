/** @fileoverview Generators and async functions. */
goog.provide('t.generators');

function* g1() { yield 1; const x = yield 2; return x; }
function* g2(a) { for (let i = 0; i < a; i++) { yield i; } }
function* g3(a) { try { yield a; } catch (e) { yield e; } finally { a(); } }
function* g4(a) { try { yield a; } finally { yield 1; } }
function* g5(a) { while (true) { if (a) break; if (yield 3) continue; a--; } }
function* g6(a) { if (yield a) { yield 1; } else { a(); } if (a) { yield 2; } if (a) { a(); } else { yield 4; } }
function* g7(a) { switch (a) { case 1: a(); break; case 2: yield 2; break; case 3: a(); default: a(); } }
function* g8(a) { for (const k in a) { yield k; } for (const k in yield a) { a(k); } }
function* g9(a) { do { yield a; } while (yield 2); }
function* g10() { yield* g1(); return arguments.length + this.x; }
function* g11(a) { out: while (a()) { for (;a.b;) { if (a) break out; yield a; if (a.c) continue out; } a(); } }
function* g12(a, b) { return a(yield b, a.x, yield 3) + a.f(b.c, yield 2) + (b && (yield 1)) + (b ? yield 1 : 2); }
function* g13(a) { try { try { yield 1; } catch (e) { a(); return; } finally { yield 2; } } catch (e) { yield 3; } }
function* g14(a) { var x = a, y = yield 1; function inner() { return x; } const z = [a(), yield inner, y]; throw z; }
function* g15() {}
function* g16(a) { a.x = yield 1; a.y += yield 2; a[a()] = yield 3; ({k: a(), m: yield 4}); a = yield 5; }
const g17 = function*() { yield 1; };
async function f1(a) { await a; const x = await a.b(); return x; }
async function f2() { return this.x + arguments.length + await 1; }
class C {
  async m(a = this.b) { return (async () => { try { return await this.x; } finally { this.y = 1; } })(); }
  async n() { return new C(await this.m()); }
  * gen() { yield this; }
}
class D extends C {
  async m() { return await super.m(); }
}
const f3 = async (x) => { if (!x) return undefined; if (!t.q) { t.q = await x([t.r]); } return await t.q; };
const f4 = async () => 1;
t.generators.all = [g1, g2, g3, g4, g5, g6, g7, g8, g9, g10, g11, g12, g13, g14, g15, g16, g17, f1, f2, f3, f4, C, D];
