/** @fileoverview PureFunctionIdentifier. */
goog.provide('test.purity');

var pg = 0; window['pg'] = function() { return pg; };
function p1() { return 1; } function p2() { pg = 1; } function p3() { throw 1; } function p4(a, b) { b.x = a; } function p5() { this.x = 1; }
function p6(a) { a = window; a.x = 1; } function p7() { var o = {}; o.x = 1; return o; } function p8() { var o = window; o.x = 1; } function p9() { var o = {}; o = window; o.x = 1; }
function pa() { try { p3(); } catch (e) { return e; } } function pb() { try { p3(); } finally { p1(); } } function pc() { try { p1(); } catch (e) { e.x = 1; } } function pd() { arguments[0] = 1; }
function pe() { p2(); } function pf() { pe(); } function pg1(a) { return a ? pg1(a - 1) : 1; } function ph(a) { p4(1, a); } function pi() { p4(1, {}); } function pj() { var o = {}; p4(1, o); } function pk() { var o = pj(); p4(1, o); }
/** @nosideeffects */ function pl() { pg++; p2(); } function pm() { pl(); } function pn() { delete window.foo; } function po() { for (pg in {}) {} } function pp() { for (var i in {}) {} for (var j = 0; j < 2; j++) {} }
function pq() { return function() { pg = 2; }; } function pr() { pq()(); } function ps() { (function() { pg = 3; })(); } function pt() { (function() { return 1; })(); } function pu() { var named = function n2() { n2.x = 1; }; named(); }
/** @constructor */ function PA() { this.q = 1; p5.call(this); } PA.prototype.m1 = function() { return this.q; }; PA.prototype.m2 = function() { this.q = 2; }; PA.prototype.m3 = function() { this.m2(); }; PA.prototype.m4 = function(o) { o.m2(); };
/** @constructor */ function PB() { pg = 4; } PB.prototype.m1 = function() { return 1; }; PB.prototype.m2 = function() { }; /** @constructor */ function PC() { PA.call(this); } goog.inherits(PC, PA);
window['r'] = [p1(), p2(), p3(), p4(1, 2), p4(1, {}), p4(1, window), p5(), new p5(), p5.call({}), p5.call(window), p5.apply({}, []), p6({}), p7(), p8(), p9(), pa(), pb(), pc(), pd(), pe(), pf(), pg1(1), ph({}), ph(window), pi(), pj(), pk(), pl(), pm(), pn(), po(), pp(), pq(), pq()(), pr(), ps(), pt(), pu()];
window['s'] = [new PA(), new PA().m1(), new PA().m2(), new PA().m3(), new PA().m4({}), new PB(), new PB().m2(), new PC(), (new PA).m4(new PA)];
var p10 = p1; var p11 = pg ? p1 : p2; var p12 = p1 || p1; var p13; p13 = p1; p13 = p7; var p14 = p1, p15 = undefined; var p16 = (0, p1); p1.zed = p1; p1.zed2 = p1.zed; p1.zed3 = function() { return 1; }; p1.zed3 += 1; var p17 = window['zz'];
window['t'] = [p10(), p11(), p12(), p13(), p14(), p15(), p16(), p1.zed(), p1.zed2(), p1.zed3(), p17(), (pg ? p1 : p7)(), (p1 || p2)(), (1, p1)(), (window.zzz)(), window['x'](), pg()];
var pns = {a: function() { return 1; }, b: function() { pg = 1; }, 'c': function() { return 2; }, get d() { return p1; }, e: p1}; window['u'] = [pns.a(), pns.b(), pns['c'](), pns.d(), pns.e(), pns];
window['v'] = [Math.sin(1), Math.random(), Math.random(2), parseInt('1', 10), isNaN(1), new Date(), new Error('a'), new RegExp('a'), new Array(1), Object.keys({}), 'a'.indexOf('b'), 'a'.replace('a', 'b'), 'a'.replace(/a/, 'b'), 'a'.match(/a/), /a/.test('a'), [].concat([]), [1].push(2), [].slice(), pg.toString(), pg.valueOf(), document.createElement('a'), window.setTimeout(p1, 1), String(1), Array.isArray([])];
function pv(a, b, c) { c.y = 1; } window['w'] = [pv(window, window, {}), pv({}, {}, window), pv(), pv.call(null, 1, 2, 3), pv.apply(null, [1, 2, 3]), pv.call(window, {}, {}, {})];
window['x'] = goog.reflect.cache({}, 'a', function() { return 1; }); window['y'] = goog.reflect.cache({}, 'a', function() { pg = 1; }, function() { return ''; }); function pw(a) { return goog.reflect.cache(a, 'b', p1); } window['z'] = pw({});
function px() { var a = [1]; a[0] = 2; a[pg] = p1(); a.length = 0; var b = a, c = p7(); b.x = 1; c.x = 1; } px(); function py() { var a = new PA; a.q = 1; a.m2(); var b = new PB; b.q = 1; } py(); function pz(o) { o.x.y = 1; } pz({});
function q1(o) { var i = {a: o}; i.b = 1; function q2() { i.c = 1; } q2(); } q1(1); function q3() { this.x.y = 1; } q3(); function q4() { window.onload(); } q4(); function q5(a, b) { q5(b, a); a.x = 1; } q5({}, window); q5(window, {});
function q6() { return [q7(), q8()]; } function q7() { return {a: q8()}; } function q8() { return q6 && q7(); } q6(); function q9(x) { var y = x; y.z = 1; x = {}; } q9({}); function qa(x) { x.a = 1; x = {}; } qa({}); function qb(x) { x.a = 1; x = window; } qb({});
/** @type {function()} */ PA.prototype.unk; new PA().unk(); PA.prototype.m5 = PA.prototype.m6 = function() { return 1; }; new PA().m5(); new PA().m6(); PA.prototype.m7 = goog.abstractMethod; new PA().m7(); PA.prototype.m8 = goog.nullFunction; new PA().m8();
