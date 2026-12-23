goog.module('m.empty');
goog.module.preventModuleExportSealing();
const e = goog.require('m.fnexport'); const d = goog.require('m.decl');
e(1); d(2);
use(goog.module.get('m.single'));
function use(x) { return goog.module.get('m.named').Cls; }
