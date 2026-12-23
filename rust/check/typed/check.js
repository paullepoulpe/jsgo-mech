// What TypeCheck and TypeValidator warn of: each warning at least once, and near misses.
/** @param {?} x @return {boolean} */ goog.isObject = function(x) { return true; };
/** @param {?} x @return {boolean} */ goog.isArrayLike = function(x) { return true; };
/** @type {!Function} */ goog.abstractMethod = function() {};
/** @constructor @struct */ function KStruct() { /** @type {number} */ this.a = 1; this.a = 'x'; }
/** @constructor @dict */ function KDict() { this['a'] = 1; }
/** @constructor */ function KPlain() { /** @type {string} */ this.s = ''; }
/** @type {number} */ KPlain.prototype.num = 1;
/** @param {number} a @param {string=} b @return {string} */ KPlain.prototype.m = function(a, b) { return a; };
/** @interface */ function KFace() {}
/** @param {number} x @return {number} */ KFace.prototype.f = function(x) {};
/** @type {string} */ KFace.prototype.p;
KFace.prototype.bad = 1;
KFace.prototype.alone;
/** @return {undefined} */ KFace.prototype.full = function() { return; };
KFace.prototype.abs = goog.abstractMethod;
/** @interface @extends {KFace} */ function KFace2() {}
/** @param {string} x @return {string} */ KFace2.prototype.f = function(x) {};
/** @constructor @implements {KFace} */ function KImpl() {}
/** @override */ KImpl.prototype.f = function(x) { return 'no'; };
/** @type {number} */ KImpl.prototype.p = 1;
/** @constructor @implements {KFace} @implements {KFace} */ function KTwice() {}
/** @constructor @implements {KPlain} */ function KNotFace() {}
/** @constructor @extends {KFace} */ function KExtFace() {}
/** @interface @extends {KPlain} */ function KFaceExt() {}
/** @constructor @dict @extends {KStruct} */ function KDictExt() {}
/** @constructor @struct @extends {KDict} */ function KStructExt() {}
/** @interface */ function KA() {} /** @type {number} */ KA.prototype.same; /** @type {number} */ KA.prototype.ok;
/** @interface */ function KB() {} /** @type {string} */ KB.prototype.same; /** @type {number} */ KB.prototype.ok;
/** @interface @extends {KA} @extends {KB} */ function KAB() {}
/** @interface @extends {KLoop2} */ function KLoop1() {}
/** @interface @extends {KLoop1} */ function KLoop2() {}
/** @constructor @extends {KPlain} */ function KSub() {}
goog.inherits(KSub, KPlain);
/** @type {number} */ KSub.prototype.m = 1;
KSub.prototype.num = 'x';
/** @override */ KSub.prototype.nothing = function() {};
/** @override */ KSub.other = 1;
/** @constructor */ function KNoTag() {} goog.inherits(KNoTag, KPlain);
/** @constructor @extends {KStruct} */ function KOther() {} goog.inherits(KOther, KPlain);
class K6 { constructor() { /** @const {number} */ this.c = 1; } get g() { return 1; } /** @param {string} x */ set g(x) {} static s() {} }
/** @constructor @extends {K6} */ function K5of6() {}
class K6b extends KPlain { /** @override */ m() { return 1; } /** @override */ zz() {} static /** @override */ q() {} } goog.inherits(K6b, KPlain);
class K6c extends KFace {}
/** @interface */ class K6d extends KPlain {}
class K6e extends (/** @type {?} */ (KPlain)) {}
/** @extends {KSub} */ class K6f extends KPlain {}
class K6g extends K6 { static s(x) { return x; } /** @return {string} */ get g() { return ''; } /** @param {number} x */ set g(x) {} }
/** @abstract */ class KAbs { /** @abstract @return {number} */ a() {} /** @abstract */ b() {} c() {} }
class KConc extends KAbs { a() { return super.a(); } c() { KAbs.prototype.b.call(this); return super.c(); } }
class KBadAbs { /** @abstract */ x() {} }
/** @constructor */ function KBadAbs2() {} /** @abstract */ KBadAbs2.prototype.x = function() {};
/** @struct */ class KS { constructor() { this.a = 1; } 'quoted'() {} ['comp']() {} /** @type {number} */ field = 'x'; /** @type {string} */ ['cf'] = 1; static /** @type {number} */ sf = ''; }
/** @dict */ class KD { plain() {} 'quoted'() {} }
/** @unrestricted */ class KU { constructor() { this.a = 1; } [Symbol.iterator]() { return 1; } }
new KAbs(); new KFace(); new (1); new KPlain; new Symbol(); new BigInt(1); new KPlain(1, 2); new KPlain(...[1]);
KPlain(); K6(); Object(1); Array(3); String(1);
(1)(); ''(); undefined(); null(); ({})(); KPlain.prototype.m(1); (new KPlain).m(); (new KPlain).m('x'); (new KPlain).m(1, 'y', 2); (new KPlain).m(...[1], 2, 3, 4);
/** @this {KPlain} */ function kthis() {} kthis(); kthis.call(new KPlain); /** @this {Object} */ function kthis2() {} kthis2();
/** @param {...number} a */ function kvar(a) {} kvar(1, 2, 'x'); kvar(); kvar(...['a']);
var kdupe = 1; { function kdupe() {} } function kout() { var kmask = 1; if (kmask) { var z = function kmask() {}; } }
(function() { /** @type {number} */ var KM = 1; { function KM() {} } });
/** @type {number} */ var ka, kb;
function kops(/** string */ s, /** number */ n, /** null */ nu, /** undefined */ u, /** !KPlain */ o, /** symbol */ y, /** bigint */ bi, /** * */ all, /** ? */ q, /** boolean */ b, /** (string|number) */ sn, /** !Array<number> */ arr, /** !Date */ d, /** (bigint|number) */ bn) {
  o | 1; 1 | o; s & y; b ^ 1; n << y; y >> 1; s >>> 2; n <<= y; n |= o; n &= s; b |= b; bi << 1; bi | n; bi & bi; bi >> bi; bi <<= bi; bn | 1; bn << 1; ~y; ~s; ~bi; ~n; ~o; ~bn;
  o - 1; s * 2; y / 1; n % s; n ** o; n -= o; n *= y; n /= s; n %= b; n **= nu; n += y; y + 1; bi + 1; bi * n; bi * bi; bi - 1n; bn * 2; bn - bn; d - d; all - 1; q * y;
  +o; +y; +bi; -o; -y; -bi; -bn; -s; o++; --y; bi++; s--; n++; bn++; !o; void o; +all;
  o < 1; s < 1; 1 > s; o < o; s < s; s <= o; y >= 1; y < y; y < s; bi < 1; bi < s; q < y; y < q; o > q; q > d; d < d; nu < 1; u < s; u < u; arr < arr; b < b; b < s; all < 1; sn < sn;
  o == 1; s == 1; s === 1; o === s; nu == u; nu === u; o != o; y == 1; y !== s; n !== s; n != s; u == n; nu != n; typeof s == 'strin'; 'number' == typeof s; typeof s === 'object'; 'foo' != typeof s; typeof s == s; typeof typeof s == 'x';
  o in o; 1 in s; y in o; s in n; s in new KStruct; o in arr; 'a' in nu; for (var k1 in new KStruct); for (var k2 in o); for (var k3 in n);
  s instanceof KPlain; o instanceof s; o instanceof KPlain; nu instanceof KPlain; o instanceof KFace; all instanceof Object; o instanceof q; sn instanceof KPlain;
  switch (s) { case 1: case 's': break; case s: default: } switch (o) { case 'x': case o: }
  with (n) {} with (nu) {} with (o) {}
  o['x']; arr['x']; arr[0]; arr[o]; arr[y]; s[0]; n[1]; nu[0]; u.x; nu.x; q[o]; q[b]; (new KStruct)['a']; (new KStruct)[y]; (new KDict).a; (new KDict)['a']; (new KDict)?.a; (new KDict)?.['a']; (new KStruct)?.['a']; nu?.[1]; u?.x; o?.x; o?.s; o?.m('x'); o?.[y]; s?.nope; q?.z; s?.[o];
  /** @type {!Object<string, number>} */ var map = {}; map[1]; map['x'] = 's'; map[y]; map.zz; /** @type {!Object<number, number>} */ var map2 = {}; map2['x']; map2[1];
  /** @type {number} */ var v1 = s; /** @type {string} */ var v2 = n, v3 = v2; /** @const {string} */ var v4 = 1; let /** number */ v5 = s, /** string */ v6 = s; v5 = 'x'; v6 += 1; v5 += 'a'; v5 ||= 'x'; v5 &&= s; v5 ??= s;
  var /** number */ [e1, /** string */ e2 = 1] = ['x', 2]; var {/** number */ s: e3, zork: e4, 'q': e5, ['c']: e6, ...e7} = o; ({a: v5} = {a: 'x'}); [v5, v6] = [s, n]; [v5] = n; ({x: v5 = ''} = {x: 1}); var {x: e8} = nu; var [e9] = o; ({a: e8} = new KDict); ({'a': e8} = new KStruct); [...v5] = arr;
  for (/** string */ var f1 of arr); for (v6 of arr); for (var f2 of o); for (var f3 of 'abc'); for (const {x: f4} of [{x: 1}]); for (const f5 of nu); for (v5 of ['a']); for (const f6 of sn);
  /** @type {KStruct} */ (o); /** @type {number} */ (s); /** @type {?} */ (s); /** @type {!KSub} */ (o); /** @type {!KPlain} */ (new KSub); /** @type {string} */ (sn); /** @type {{a: string}} */ ({a: 1}); /** @type {!KFace} */ (o); /** @type {function(number)} */ (function(/** string */ x) {});
  o.nope; o.nope = 1; o.nope.more; if (o.maybe) {} if (o.maybe2 != null) {} typeof o.maybe3; o.maybe4 && 1; !o.maybe5 || 1; while (o.maybe6) {} o.maybe7 === undefined; o.maybe8 === null; o.maybe9 instanceof KPlain; (o.maybe10) ? 1 : 2; goog.isObject(o.maybe11); Array.isArray(o.maybe12); goog.isArrayLike(o.maybe13); /** @type {?} */ (o.maybe14); if (/** @type {?} */ (o.maybe15)) {} o.maybe16?.x; o.maybe17?.(); o.maybe18?.[0]; o.maybe19++; o.maybe20 += 1; do {} while (o.maybe21); for (; o.maybe22;) {} o.maybe23 == void 0; o.maybe24 ?? 1; o.maybe25 == 1; undefined != o.maybe26;
  (new KStruct).nope; (new KStruct).nope = 1; (new KStruct).nope++; (new KStruct).nope2 += 1; if ((new KStruct).nope) {} (new KStruct).nope(); (new KSub).num = 's'; sn.length; sn.foo; sn.foo = 1; (b ? o : new KStruct).zip; (b ? o : new KStruct).zip = 1; (b ? new KStruct : new K6).a = 1; (b ? new KStruct : new K6).zap = 1; (b ? o : d).num; (b ? o : null).num; (b ? o : u).nope; n.toFixed(); n.zz; all.x; q.nowhere; KEnum.NONE; KEnum.A.x; KEnum['A']; KEnum.A = 1; Object.prototype.zork2; ({}).zork3; (/** @type {!Object} */ (o)).zork4; (/** @type {{a: number}} */ ({a: 1})).b; (/** @type {{a: number}} */ ({a: 1})).b = 1;
  o.m = 1; o.s = 1; o.num = 'x'; KPlain.prototype = 1; KPlain.prototype = {}; o.constructor = 1; o.m = function() { return 1; }; arr.length = 'x'; o.s ||= 1; o.num += 'x'; o.num -= 1;
  /** @type {!ReadonlyArray<number>} */ var ro = [1]; ro[0] = 1; ro.length = 1; ro[0]++; (b ? ro : arr)[0] = 1; ro.x = 1; arr[0] = 1;
  delete o.s; delete arr[0]; [...n]; [...arr, ...'x', ...nu]; ({...o, ...nu, ...n}); kvar(...n); new KPlain(...o);
}
/** @enum {number} */ var KEnum = {A: 1, B: 'x', C: KEnum0}; /** @enum {string} */ var KEnum2 = KEnum; /** @enum */ var KEnum3 = KEnum; var KEnum0 = 1;
/** @type {KEnum} */ var ke = 1; ke = KEnum2.A; /** @type {KEnum} */ var ke2 = KEnum.A;
/** @return {number} */ function kr1() {} /** @return {number} */ function kr2() { return; } /** @return {number} */ function kr3() { return 's'; } /** @return {number} */ function kr4(x) { if (x) return 1; } function kr5() { return 1; } /** @return {undefined} */ function kr6() { return 1; } /** @return {number|undefined} */ function kr7(x) { if (x) return 1; } /** @return {number} */ function kr8() { throw 1; }
/** @constructor */ function KRet() { return 1; } /** @constructor */ function KRet2() { return; }
/** @return {number} */ async function ka1() { return 1; } /** @return {!Promise<number>} */ async function ka2() { return 's'; } /** @return {!Promise<number>} */ async function ka3() { return Promise.resolve(''); } /** @return {!Promise<number>} */ async function ka4() {} /** @return {!Promise<number>|string} */ async function ka5(x) { if (x) return 1; return Promise.resolve(1); } async function ka6() { return 1; } /** @return {!IThenable<number>} */ async function ka7() { return 1; } var ka8 = async () => 1, /** function(): string */ ka9 = async () => 1;
/** @return {number} */ function* kg1() {} /** @return {!Generator<number>} */ function* kg2() { yield 's'; yield; yield 1; yield* [1]; yield* ['s']; yield* 1; return 's'; } /** @return {!Iterable<number>} */ function* kg3() { yield 's'; } /** @return {!Iterator<string>} */ function* kg4() { yield 1; yield* 'abc'; } /** @return {!Generator<number, string, boolean>} */ function* kg5() { var x = yield 1; return 1; }
/** @return {number} */ async function* kag1() {} /** @return {!AsyncGenerator<number>} */ async function* kag2() { yield 's'; yield Promise.resolve(1); yield Promise.resolve('s'); yield* [1]; yield* ['s']; yield* kag2(); yield* 1; yield; return 's'; } /** @return {!AsyncIterable<number>} */ async function* kag3() { yield ''; for await (/** string */ const x of kag2()) {} for await (const y of 1) {} for await (const z of [Promise.resolve(1)]) {} }
/** @param {!ITemplateArray} a @param {number} b */ function ktag(a, b) {} ktag`x${1}`; ktag`x${''}`; ktag`x`; ktag`${1}${2}`; /** @param {number} a */ function ktag2(a) {} ktag2`x`; function ktag3() {} ktag3`x${1}`; (1)`x`; KStruct`x`; String.raw`x${1}`; /** @type {?} */ (1)`x`;
/** @typedef {{a: number, b: (string|undefined), c: !Array<number>}} */ var KRec; /** @type {KRec} */ var krec = {a: 's', d: 1}; /** @type {KRec|null} */ var krec2 = {b: 1}; /** @param {!KRec} x */ function krecf(x) {} krecf({a: 1, c: []}); krecf({a: 1, c: 1}); krecf(new KPlain);
/** @record */ function KRecord() {} /** @type {number} */ KRecord.prototype.x; /** @type {string|undefined} */ KRecord.prototype.y; /** @return {number} */ KRecord.prototype.go = function() {}; /** @type {!KRecord} */ var krecord = {x: 's', go() { return ''; }}; /** @type {KRecord} */ var krecord2 = {y: 1}; /** @constructor @implements {KRecord} */ function KRecImpl() {}
/** @constructor @template T */ function KBox(/** T */ x) { /** @type {T} */ this.v = x; this.v = 1; } /** @param {T} y @return {T} */ KBox.prototype.swap = function(y) { this.v = 's'; return y; }; /** @type {!KBox<number>} */ var kbox = new KBox('s'); kbox.swap('x'); kbox.v = 's'; /** @constructor @extends {KBox<string>} */ function KBoxS() {} /** @param {number} y @return {number} */ KBoxS.prototype.swap = function(y) { return y; };
/** @constructor @template {string} S */ function KBound() {} /** @type {!KBound<number>} */ var kbound; /** @type {!KBound<string>} */ var kbound2; /** @param {!KBound<number>} x @return {!Array<!KBound<boolean>>} */ function kboundf(x) { return []; } /** @type {!KBound<number>|string} */ var kbound3 = ''; /** @type {function(!KBound<null>)} */ var kbound4;
/** @type {!Object<!KPlain, number>} */ var kkey1 = {}; /** @type {!Object<!Date, number>} */ var kkey2 = {}; /** @type {Object<{a: number}, number>} */ var kkey3; /** @param {!Object<!KStruct, number>} x @return {!Array<!Object<!KStruct, string>>} */ function kkeyf(x) { return []; } /** @typedef {!Object<!Array<!KStruct>, number>} */ var KKeyT; /** @type {function(!Object<!KStruct, number>): number} */ var kkey4; /** @type {!Object<KEnum, number>} */ var kkey5; /** @type {!Object<!KFace, number>} */ var kkey6; /** @constructor */ function KStr() {} /** @override */ KStr.prototype.toString = function() { return ''; }; /** @type {!Object<!KStr, number>} */ var kkey7; /** @type {!Object<(!KStr|!KStruct), number>} */ var kkey8; /** @type {!Object<!Array<string>, *>} */ var kkey9; /** @type {!Object<!Array, *>} */ var kkey10; /** @type {!Object<boolean, *>} */ var kkey11;
/** @implicitCast */ KPlain.prototype.implicit; /** @implicitCast @type {number} */ KPlain.prototype.implicit2; (new KPlain).implicit2 = 's';
/** @struct */ var kstructlit = {a: 1, 'b': 2, get c() { return 1; }, ['d']: 1, e() {}, ...{}}; /** @dict */ var kdictlit = {a: 1, 'b': 2}; var ks1 = /** @struct */ ({a: 1, 'b': 2}), kd1 = /** @dict */ ({a: 1, 'b': 2, c() {}}); ks1.x = 1; ks1['a']; kd1.a; kd1['a'];
KSub.prototype = {num: 'x', /** @override */ m: 1, /** @override */ nope: 2, /** @abstract */ abs() {}, [Symbol.iterator]: 1}; KImpl.prototype[Symbol.iterator] = 1; /** @type {number} */ KImpl.prototype[Symbol.iterator] = 's'; ({[Symbol.iterator]: 1, [KPlain]: 1, [1]: 1, get x() { return 1; }, set x(y) {}});
class KSym { /** @return {number} */ [Symbol.iterator]() { return 1; } static [Symbol.hasInstance](x) { return true; } } class KSym2 extends KSym { /** @return {string} */ [Symbol.iterator]() { return ''; } /** @override */ [Symbol.toPrimitive]() {} } (new KSym2)[Symbol.iterator] = 1; ({[Symbol.iterator]: ke} = new KSym);
class KGet { /** @return {number} */ static get a() { return 1; } /** @param {string} x */ static set a(x) {} get b() { return 1; } /** @param {string} x */ set b(x) {} /** @return {string} */ get c() { return ''; } set c(x) {} }
import(`x`); import(1); import(null); if (1 == 's') {} if (KPlain == KPlain) {} if (null == undefined) {} if (undefined === null) {} (function() { this.x; })(); (() => this)(); var ksuper = {__proto__: null, x() { return super.x; }};
/** @param {function(number): string} f */ function kfn(f) {} kfn(function(/** string */ a) { return 1; }); kfn((a, b) => ''); kfn(kops); kfn(null); kfn(function(a) {}); /** @type {function(new:KPlain)} */ var kctor = KStruct; new kctor().zz; /** @type {function(this:KPlain)} */ var kthisfn = function() { this.nope; }; kthisfn();
/** @param {!KPlain} a @param {!KStruct=} b */ function kmis(a, b) {} kmis(new KStruct, new KPlain); kmis(null); kmis(undefined, null); kmis([new KPlain]); kmis(/** @type {KPlain|KStruct} */ (null)); (function(/** !Array<!KPlain> */ x) {})([new KStruct]); (/** @type {!KBox<!KPlain>} */ (kbox)).v = new KStruct;
try {} catch (kex) { kex.zork5; } var knt = function() { return new.target; }; /** @suppress {checkTypes} */ function ksup() { /** @type {number} */ var x = ''; } /** @const */ ns.kconst = {}; ns.kconst.sub = 1; ns.kconst.sub = 's'; ns.kundeclared = 1; ns.kundeclared = 's'; /** @type {number} */ ns.kdeclared = 's'; ns.kdeclared = 's'; /** @type {number} */ ns.kdeclared2; ns.kdeclared2 = '';
/** @interface */ class KI1 { /** @return {number} */ a() {} b() { return 1; } } /** @implements {KI1} */ class KI2 { a() { return 's'; } } /** @implements {KI1} */ class KI3 { constructor() { this.a = 1; this.b = () => 1; } } /** @abstract @implements {KI1} */ class KI4 {} class KI5 extends KI4 {} /** @extends {KI1} @interface */ class KI6 { /** @return {string} */ a() {} } /** @implements {KI6} */ class KI7 { /** @return {number} */ a() { return 1; } b() {} }
/** @interface @template T */ function KTFace() {} /** @constructor @implements {KTFace<string>} @implements {KTFace<number>} */ function KTTwice() {} /** @interface @extends {KTLoop<string>} @template T */ function KTLoop() {}
