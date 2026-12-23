class A {}
class B extends A.b { constructor(a) { super(a); super.x; super['y'](); } ; static s() {} static async t() {} static *u() {} static async *v() {} }
class C extends (a, b) {
  a; b = 1; static c; static d = 2; 'e'; 'f' = 3; [g]; static [h] = 4; 5 = 6; #i; #j = 7; static #k; static
  l
  #m() { return this.#i + this?.#j + (#i in this) } static #n() {} get #o() { return 1 } set #o(v) {} async #p() {}
  get q() { return 1 } set q(v) {} static get r() {} static set r(v) {} get [s]() {} static set [s](v) {} get 't'() {} 'u'() {} [v]() {} static async [w]() {} async 'x'() {}
  static { a; { b } } static /* z */ { 'use strict' }
  static static() {} get() {} set() {} async() {} static async() {} get = 1; set; async; constructor_() {}
  if() {} 8() {} *9() {} static *[z]() {}
}
x = class {}; x = class D extends E {}; (class { a = () => this })
