/** @fileoverview Globals and their properties of window. */
var winPlain;
/** @type {number} */ var winTyped;
/** @const */ var winNamespace = {};
/** @const {number} */ var winConst;
/** @const */ var winAlias = winNamespace;
/** @const */ var winAlias2 = winNamespace.a.b;
/** @constructor @extends {Foo} @suppress {x} */ function WinClass() {}
/** @constructor @param {number} a */ var WinClass2 = function(a) {};
/** @interface */ function WinInterface() {}
/** @record */ var WinRecord;
/** @enum {string} */ var WinEnum = {A: 'a'};
/** @param {number} a @suppress {duplicate, const} */ function winSuppressed(a) {}
/** @suppress {duplicate} */ var winSuppressed2;
/** @typedef {number} */ var winTypedef;
var /** number */ winInline, winSecond = {};
function /** string */ winInlineReturn(/** number */ a) { var inner; }
if (winPlain) { var winInIf; function winFunctionInIf() {} }
var winOr = winOr || {};
let winLet; const winConst2 = 1; class WinClass3 {}
