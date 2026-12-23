/** @fileoverview @suppress {checkTypes,missingProperties,const} */
window['b1'] = new OnlyB().get(); window['b2'] = OnlyB.staticPart; window['b3'] = new BothBC().run();
/** @noinline */ function fromB(x) { window['fromB'] = x; return literal; }
window['b4'] = both;
OnlyB.prototype.more = function() { return window['more']; };
