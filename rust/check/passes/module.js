goog.module('mod.one');
goog.module.declareLegacyNamespace();
const Klass = goog.require('p.Klass');
const {A} = goog.require('p.en');
class Sub extends Klass { constructor() { super(); /** @const */ this.z = A; } }
/** @const {number} */ exports.num = 1;
exports.Sub = Sub;
let Map = 1; use(Map); function use(x) {}
