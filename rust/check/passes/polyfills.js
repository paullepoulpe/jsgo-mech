// Guards of polyfills (GuardedCallback) and features that need runtime libraries.
function f1() { if (!Map) return; new Map(); }
function f2() { if (typeof Set === 'undefined') { throw 1; } new Set(); { new Set(); } }
function f3(x) { return x.includes && x.includes(1); }
function f4(x) { return Symbol ? Symbol('a') : Symbol; }
function f5(x) { (Array.from || f3)(x); return Array.from ? Array.from(x) : null; }
function f6(/** ? */ x) { if (x.fill) { x.fill(0); } x.fill(1); }
function f7() { var Promise = 1; return Promise; }
function f8() { return window.Promise; }
function f9() { return globalThis.WeakMap && new WeakMap(); }
function f10() { return String(WeakSet) && new WeakSet(); }
function f11(/** !Array<number> */ a, /** !Iterator<number> */ i, /** ? */ u) { a.map(x => x); i.map(x => x); a.flatMap(x => [x]); u.take(3); }
function f12(/** !Set<number> */ a, /** string */ s) { a.union(a); s.at(1); s.padStart(3); s?.padEnd(3); }
function f13() { return Object.assign && (Object.assign, Object.assign({}, {})); }
function f14() { if (Object.entries) return Object.entries({}); else return Object.values({}); }
function f15() { return Math.sign?.(3); }
function f16() { if (Number.isNaN) { if (Number.isNaN) { Number.isNaN(1); } Number.isNaN(2); } }
function f17(x = Reflect, ...r) { return [...r, x.apply]; }
class A { get g() { return 1; } static async m() { await 1; } }
class B extends A { constructor() { super(); } *gen() { yield* [1]; } }
async function* ag() { for await (const x of ag()) yield x; }
var {a1, ...rest} = {a1: 1, ...{b: 2}};
var [h, ...t] = [1, 2, 3];
for (const x of t) { `a${x}`; f3`b`; }
goog.isObject(Object.is) && Object.is(1, 1);
/** @suppress {duplicate} */ var URLSearchParams2 = goog.global.Uint8Array;
