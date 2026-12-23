/** @fileoverview Classes. */
goog.provide('t.classes');

class Base {
  /** @param {number} a */
  constructor(a) { /** @const */ this.a = a; }
  /** @return {number} */
  one() { return this.a; }
  static make(x) { return new Base(x); }
  static self() { return this.make(1); }
  /** @return {number} */
  get wide() { return this.a; }
  /** @param {number} v */
  set wide(v) { this.b = v; }
  static get st() { return 3; }
}
class NoConstructor extends Base {
  one() { return super.one() + 1; }
  static make(x) { return super.make(x); }
  get2() { return super.a; }
  get3() { return super.wide; }
}
class Derived extends Base {
  constructor() { super(4); this.c = () => this.a; }
  one() { const f = () => this.a + super.one(); return f(); }
}
class Middle extends Base {
  constructor(x) { if (x) { super(1); } else { super(2); } this.d = 1; }
}
const X = class Inner extends Derived { two() { return Inner; } };
t.classes.Y = class {
  constructor(a = 1, b = a) { this.a = a; this.b = b; }
  /** @nocollapse */ static s() { return this; }
};
t.classes.Z = class Z2 extends t.classes.Y { m() { return Z2.s(); } };
let W = [class { a() {} }, class extends Base {}];
class Err extends Error { constructor(m) { super(m); this.name = 'x'; } }
class Obj extends Object { constructor() { super(); this.name = 'x'; } }
class Arr extends Array {}
class Arr2 extends Array { constructor(a) { super(a); this.q = a; } }
class Mixed extends (Math.random() > 2 ? Base : Derived) {}
function mixin(S) { return class extends S { constructor(...a) { super(...a); } mm() {} }; }
class Used extends mixin(Base) {}
class Fields { x = 1; y; static z = 2; static w = Fields.z + 1; ['q' + 1] = 3; m() { return this.x; } }
class Fields2 extends Base { x = this.a; constructor() { super(1); this.t = 1; } }
/** @interface */ class I { foo() {} }
/** @interface */ class J extends I { bar() {} }
/** @unrestricted */ class Comp { ['a' + 1]() {} static ['b']() {} get ['c']() { return 1; } }
function inFunction() {
  class L { m() { return L; } }
  const M = class extends L {};
  return [new L, new M, new X, W];
}
t.classes.use = [Base, NoConstructor, Derived, Middle, Err, Obj, Arr, Arr2, Mixed, Used, Fields, Fields2, Comp, inFunction];
