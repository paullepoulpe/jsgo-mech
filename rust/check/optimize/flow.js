// FlowSensitiveInlineVariables.
/** @noinline */ function flowUse(/** ? */ a, /** ? */ b) { window['use'](a, b); return window['r']; }
/** @noinline @nosideeffects */ function flowPure(/** ? */ a) { return window['pure'] + a; }
window['f0'] = function(p, q) { var x; x = p + 1; flowUse(x, q); x = q + 2; flowUse(x, 1); };
window['f1'] = function(p, q) { var x; if (p) { x = q + 1; } else { x = q + 2; } flowUse(x, x); x = 5; return x; };
window['f2'] = function(p, q) { var x; x = p; p = q; flowUse(x, p); x = q; return x; };
window['f3'] = function(p, q) { var x; x = p; flowUse(q, 1); q = 7; return x + q; };
window['f4'] = function(p, q) { var x; x = flowPure(p); flowUse(q, 1); q = x; x = 1; return x + q; };
window['f5'] = function(p, q) { var x; x = flowPure(p); q = 3; q = x + q; x = 1; return x + q; };
window['f6'] = function(p, q) { var x = p; for (var i = 0; i < q; i++) { flowUse(x, i); x = i; } x = p + 2; return x; };
window['f7'] = function(p, q) { var x; x = p + 1; arguments[0] = q; flowUse(x, 1); x = q; return x; };
window['f8'] = function(p, q) { var x, y; x = p + 1; y = x + 2; x = 3; flowUse(y, x); y = x; x = q; return x + y; };
window['f9'] = function(p, q) { var x; try { x = p + 1; flowUse(q, 1); return x; } catch (e) { x = e; flowUse(x, 2); } x = 4; return x; };
window['f10'] = function(p, q) { var x; x = p + 1; q && (x = 2); flowUse(x, 1); x = q; return q ? x : 1; };
window['f11'] = function(p, q) { var x; x = p + 1; window['g'] = function() { return x; }; x = 2; flowUse(x, 1); };
window['f12'] = function(p, q) { var x; x = function() { return window['a']; }; flowUse(x, 1); x = function() { return q; }; flowUse(x, 2); x = function(z) { return z; }; flowUse(x, 3); };
window['f13'] = function(p, q) { var x; l: x = p + 1; flowUse(x, 1); x = q; switch (x) { case 1: x = 2; return x; default: x = p; } return x; };
window['f14'] = function(p, q) { var x; x = p + 1; if (q) { flowUse(1, 2); } return x; x = 1; return x; };
window['f15'] = function(p, q) { var x; x = p + 1; if (q) { p = 2; } flowUse(p, 1); x = x + p; return x; };
window['f16'] = function(p, q) { var x; x = p; q.a = 1; flowUse(q, x); x = q.b; flowUse(x, 1); x = 1; q.a = x; };
window['f17'] = function(p, q) { var x, y; y = x = p; flowUse(x, 1); flowUse(y, 1); x = q; y = x; x = 2; return y + x; };
window['f18'] = function(p, q) { var x; x = p; do { flowUse(1, 1); if (q) break; } while (window['c']); x = x + 1; for (var k in x) { x = k; flowUse(x, 1); } x = 3; return x; };
window['f19'] = function(p, q) { p = q + 1; flowUse(p, 1); p = q; q = p + 1; p = 1; return p + q; };
window['f20'] = function(p, q) { var x, y; x = p; y = p; p = 1; flowUse(y, 1); x = y = q; flowUse(x, p); y = 0; return y; };
window['f21'] = function(p, q) { var x, y; x = 1; if (p) return x; x = p + q; y = x * 2; x = y - 1; y = 3; return [x, y]; };
window['f22'] = function(p) { var x, y; x = flowPure(1); y = flowPure(2); p.z = 3; x = x + 1; return x + y; };
window['f23'] = function(p, q) { var x; x = p; p = p + x; x++; x = q; x += 1; p = x; x = 0; return p + x; };
window['f24'] = function(p, q) { var x; try { x = p + 1; } finally { flowUse(x, 1); } x = q; while (p) { p--; flowUse(p, 1); } return x; };
window['f25'] = function(p, q) { var x; x = p + 1; while (q) { if (q > 4) { flowUse(q, 2); } q--; } x = x + 2; return function() { return q; }; };
