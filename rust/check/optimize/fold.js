/** @fileoverview @suppress {checkTypes,uselessCode,suspiciousCode,missingProperties,const,strictPrimitiveOperators,strictMissingProperties} */
/** @type {?} */ var foldAny = window['any'];
/** @type {string} */ var foldString = window['string'];
/** @type {number} */ var foldNumber = window['number'];
/** @type {boolean} */ var foldBoolean = window['boolean'];
/** @noinline */ function foldUse(...all) { window['used'] = all; }
function foldAll(/** ? */ x, /** ? */ y, /** string */ s, /** number */ n, /** boolean */ b) {
  // numbers
  foldUse(1 + 2, 1 - 2, 3 * 4, 1 / 3, 6 / 3, 5 % 3, 2 ** 10, 1 / 0, 5 % 0, 0 / 0, 1e300 * 1e300, 7 & 3, 7 | 8, 7 ^ 2);
  foldUse(1 << 3, -1 >>> 0, -8 >> 1, 1.5 << 1, 1 << 32, 2 ** 53 + 1, 0.1 + 0.2, 1e21 + 1, 123456789 * 987654321, 1 / 1e7);
  foldUse(n + 0, 0 + n, n - 0, 0 - n, n * 1, 1 * n, n / 1, n * 0, x * 1, x - 0, x + 0, x & 1 & 3, x | 1 | 2, x ^ 1 ^ 3, 1 & x & 3);
  foldUse(-x, +n, +x, -(-4), - -x, ~5, ~~5, ~1.5, -'5', +'0x10', +true, +null, +undefined, -undefined, +'', +'a', +[], +{});
  foldUse(x - '5', x * true, x / null, '3' - 1, true + 1, null + 1, undefined + 1, [] + 1, x - (y, '3'), x - (y ? '1' : '2'), x - (y || '1'));
  foldUse(void 1, void x, void foldUse(), void 0);
  // text
  foldUse('a' + 'b', 'a' + 1, 1 + 'a', 'a' + null, 'a' + [1, 2], [1, 2] + 'a', 'a' + undefined, 'a' + 1.5e30, 'a' + true, 'a' + -0);
  foldUse(x + 'a' + 'b', x + 'a' + 1, 'a' + (1 + x), 'a' + ('b' + x), x + 'a' + ('b' + y), x + 1 + 'a', 1 + 2 + x, x + 'a' + 1 + y, '' + s, s + '', '' + x, x + '' + 'a');
  foldUse('a' + (1 + (s + 'b')), x + 'a' + (1 + (s + 'b')), x + 'a' + (1 + y), 'x' + new String('a'), 'x' + new String(), x[new String('a')], 'x' + new String(y));
  // comparisons
  foldUse(1 < 2, 'a' < 'b', '1' < 2, null == undefined, null === undefined, null == 0, NaN == NaN, NaN != NaN, x === x, x < x, x > x, x <= x, typeof x == typeof x, 1 == '1', 1 === '1', true == 1, [] == '', 'a' == 'a', 'a' != 'b');
  foldUse(undefined == x, void 0 === void 0, typeof x < typeof x, '\v' < 'a', '\v' == '\v', 1 == true, null >= 0, '10' < '9', 'b' > 'a', {} == {}, [] === [], null == false, !x == !x, !0 === !1);
  // booleans
  foldUse(!1, !0, !'', !'a', ![], !x, !!x, !null, !undefined, !NaN, !foldUse, !(x, 1), !{}, !function() {});
  foldUse(1 && x, 0 && x, 1 || x, 0 || x, x && 1, x || 0, (x && 1) && y, (x || 0) || y, (foldUse(), 1) && y, (foldUse(), 0) && y, null ?? x, 1 ?? x, x ?? 1, (foldUse(), null) ?? y);
  // typeof, instanceof
  foldUse(typeof 1, typeof 'a', typeof null, typeof {}, typeof [], typeof undefined, typeof x, typeof function() {}, typeof !0, typeof void 0, typeof /a/, typeof [x]);
  foldUse(1 instanceof x, {} instanceof Object, [] instanceof Object, {} instanceof x, 'a' instanceof Object, x instanceof Object, (function() {}) instanceof Object);
  // properties
  foldUse([1, 2, 3][1], [1, 2, 3][5], [1, 2, 3][-1], [1, , 3][1], [x, y][0], [foldUse(), 1][1], [1, 2]['1'], [1, 2]['01'], [1, 2][1.5], [1, 2].length, [foldUse()].length, 'abc'.length, 'abc'[1], 'abc'[7], 'a\u1234b'[2], 'abc'['1'], 'ab\ud83d\ude00'.length);
  foldUse({a: 1}.a, {a: 1, a: 2}.a, {a: 1}['a'], {a: x}.b, {a: foldUse(), b: 1}.b, {a: function() { return 1; }}.a(), {a: function() { return this; }}.a(), {get a() { return x; }}.a, {set a(v) {}}.a, {a: 1, set a(v) {}}.a, {a: 1, get b() { return 2; }}.a, {'a-b': x}['a-b']);
  [1, 2][0] = x;
  ({a: 1}).a = x;
  // assignments
  x += 1; x -= 1; x *= y; x /= 2; x |= 1; x &= y; x <<= 1; x ^= '5'; y.a += 1; y[x] -= 1; foldUse().a += 1; x **= 2;
  x -= -1; x += 'a';
  foldUse(x, y);
  // methods
  foldUse('abc'.indexOf('b'), 'abc'.indexOf('c', 1), 'abcabc'.lastIndexOf('b'), 'abc'.indexOf('x'), 'abc'.lastIndexOf('a', 0), 'a1'.indexOf(1), 'abc'.indexOf(''), 'abc'.lastIndexOf('', 1), 'abc'.indexOf('a', x));
  foldUse('abc'.includes('b'), 'abc'.includes('a', 1), 'abc'.startsWith('ab'), 'abc'.startsWith('b', 1), 'abc'.endsWith('bc'), 'abc'.endsWith('b', 2), 'abc'.endsWith('c', null), 'abc'.endsWith('c', undefined), 'abc'.startsWith('a', -5), 'abc'.at(1), 'abc'.at(-1), 'abc'.at(5), 'abc'.at(), 'abc'.at(1.7));
  foldUse('abc'.charAt(1), 'abc'.charAt(7), 'abc'.charCodeAt(1), 'abc'.charAt(x), 'abcdef'.substr(1, 2), 'abcdef'.substr(2), 'abcdef'.substring(1, 3), 'abcdef'.slice(2), 'abcdef'.slice(-1), 'abcdef'.substring(3, 1), 'abc'.substr(1, 9));
  foldUse(s.substr(1, 1), s.substring(2, 3), s.slice(2, 3), x.slice(2, 3), s.slice(x, 3), s.substr(-1, 1), s.substring(4, 6));
  foldUse('aBc'.toLowerCase(), 'aBc\u00df'.toUpperCase(), ' a b\t\n'.trim(), ' a '.trimStart(), ' a '.trimEnd(), ' a '.trimLeft(), '\v a\ufeff'.trim());
  foldUse('abab'.replace('a', 'x'), 'abab'.replaceAll('a', 'x'), 'ab'.replace('x', 'y'), 'ab'.replace('a', '$1'), 'ab'.replaceAll('', '-'), 'ab'.replace('', '-'), 'ab'.replace(/a/, 'b'));
  foldUse('a,b,c'.split(','), 'a,b,c'.split(',', 2), 'abc'.split(''), 'abc'.split(), 'abc'.split(null), ''.split(','), 'a,'.split(','), 'abc'.split('', 0), 'abc'.split(/b/), 'abc'.split('b', -1));
  foldUse(parseInt('12', 10), parseInt('0x1f'), parseInt('12px'), parseInt('z', 36), parseInt('-5'), parseInt('+7'), parseInt(' 8 '), parseInt('9', 2), parseInt('', 10), parseInt(12.7), parseInt('99999999999999999999'), parseInt('1', 1), parseInt('0b1'), parseInt(-0));
  foldUse(parseFloat('1'), parseFloat('1.5'), parseFloat('1.50'), parseFloat('.5'), parseFloat('0.5'), parseFloat('5.'), parseFloat('0'), parseFloat('1e3'), parseFloat('1.5x'), parseFloat('Infinity'), parseFloat('NaN'), parseFloat(2.5), parseFloat('-1.5'), parseFloat('1.0E10'), parseFloat('00.5'), Number.parseInt('5', 10), Number.parseFloat('2.5'));
  foldUse(Number.isFinite(1), Number.isFinite(1 / 0), Number.isNaN(NaN), Number.isNaN(1), Number.isNaN('a'), Number.isSafeInteger(2 ** 53), Number.isSafeInteger(2 ** 53 - 1), Number.isSafeInteger(1.5), Number.isFinite(x), Number.isFinite([1]), Number.isFinite([x]), Number.isNaN(undefined));
  foldUse(Math.abs(-1), Math.ceil(1.2), Math.floor(-1.2), Math.round(1.5), Math.round(-1.5), Math.round(-0.5), Math.round(0.4), Math.sign(-3), Math.sign(0), Math.trunc(-1.7), Math.fround(1.5), Math.fround(0.1), Math.clz32(1), Math.clz32(-1), Math.max(1, 3, 2), Math.min(1, -3, 2), Math.max(), Math.min(), Math.max(NaN, 1), Math.max(-0, 0), Math.min(0, -0), Math.imul(3, 4), Math.imul(65536, 65536), Math.imul(1), Math.pow(2, 8), Math.pow(1, NaN), Math.pow(2, 0.5), Math.abs('-5'), Math.abs(x), Math.sin(1));
  foldUse(Array.of(1, x), Array.isArray([]), Array.isArray({}), Array.isArray(1), Array.isArray(x), Array.isArray(), Array.isArray(1, 2));
  foldUse(['a', 'b', 'c'].join(''), ['a', 'b'].join(), ['a', x, 'b', 'c', 'd', 'e'].join(''), ['a', null, undefined, , 1, true].join('-'), [].join('a'), [x].join(''), ['a', 'b'].join(','), ['a', 'bbbbbbb', 'c', x].join('--'), ['a', 'b'].join(x), ['a', 'b'].join(undefined), ['abcdefgh', 'b', x, 'c', 'ddd'].join(null));
  foldUse([].concat([1]), [].concat(x), [1].concat(2).concat(3), [1].concat(foldUse()).concat(x, y), x.concat(1).concat(2), [].concat([1].concat(2)), [1].concat(2).concat(foldUse()));
  Object.defineProperties(x, {});
  return Object.defineProperties(y, {});
}
foldAll(foldAny, foldAny, foldString, foldNumber, foldBoolean);
foldAll(foldNumber, foldString, 'a', 3, true);
