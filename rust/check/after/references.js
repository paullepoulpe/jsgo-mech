/** @param {?JavaInteger} a @param {!JavaInteger|undefined} b @param {!MathLong} c @param {*} d @param {number} e @param {JavaInteger|MathLong} f */
function references(a, b, c, d, e, f) {
  a == b; a === b; a != b; a !== b; a < b; a == null; a === undefined; null != a; a == d; d == a; e == e; e == a;
  c == a; a == c; c === c; f == f; f == d; JavaInteger == JavaInteger; MathLong === d; new LongLike() == d; integer1 == d;
  a == JavaInteger.prototype; (a || null) == d; c == void 0; c == (1, null);
}
