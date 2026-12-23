super.x; super(); var o = { m() { super(); super.x; }, get g() { super(); }, f: function() { super.x; }, a: () => super.x, [c]() { super(); } };
class A { constructor() { super(); this.x; super.y; } m() { super(); super.m(); } static s() { super(); } [z]() { super(); } get g() { super(); return 1; } }
class B extends A { constructor() {} } class C extends A { constructor() { return {}; } } class D extends A { constructor() { this.x = super.y; super(); this.y; super.z; } }
class E extends A { constructor() { const f = () => super(); const g = () => { this.x; super.a; () => super.c(); return 1; }; } }
class F extends A { x = 1; constructor() { if (z) { super(); } } } class G extends A { x = super.y; constructor() { return; super(); } } class H extends A { x = super(); constructor() { super(); super(); } }
class I extends A { #p = 1; constructor() { z || super(); } } class J extends A { #q() {} constructor() { const x = super(); } } class K extends A { x; constructor() { try { super(); } finally {} } }
class L extends A { x; constructor() { try {} finally { super(); } } } class M extends A { x; constructor() { for (super(); ;) {} } } class N extends A { x; constructor() { { super(); } } }
class O extends A { x; constructor() { while (super()) {} } } class P extends A { x; constructor() { for (const y of super()) {} } } class Q extends A { x; constructor() { switch (super()) { case 1: } } }
class R extends A { static { super.x; super(); function f() { super.x; } } static y = () => super.x; [super.z] = 1; static z; constructor() { z ? super() : super(); } } var z, c;
class S extends A { x; constructor() { function f() { super(); this.x; return 2; } f(super()); } } class T extends A { x; constructor(a = super()) { a; } } class U extends A { x; constructor() { a?.[super()]; } }
class V extends A { constructor() { return super(); } } class W extends A { x; constructor() { super(); return; } } class X1 extends A { constructor() { super.x(); super(); } }
