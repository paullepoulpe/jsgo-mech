goog.provide('lib.a');
goog.provide('lib.a.b');
goog.provide('lib.a');
goog.provide('lib.');
goog.provide('class.x');
goog.provide('x.class');
goog.provide();
goog.provide(lib);
goog.provide('one', 'two');
goog.require('lib.a');
goog.require('lib.late');
goog.require('lib.never');
goog.require();
goog.require(x);
goog.requireType();
goog.requireType('lib.never');
goog.requireDynamic();
goog.requireDynamic('lib.never');
goog.requireDynamic('lib.late');
goog.maybeRequireFrameworkInternalOnlyDoNotCallOrElse();
goog.maybeRequireFrameworkInternalOnlyDoNotCallOrElse('x');
goog.setTestOnly();
goog.setTestOnly('why');
goog.setTestOnly(1);
goog.forwardDeclare('lib.never');
goog.forwardDeclare(1);
var alias = goog.require('lib.a');
var alias2 = goog.forwardDeclare('lib.a');
if (alias) { goog.require('lib.a'); }
function inside() {
  goog.require('lib.a');
  goog.module.get('lib.a');
  goog.module.get('lib.never');
  goog.module.get(1);
  var x = goog.module.get('mod.a').x;
  goog.requireDynamic('lib.a');
}
function own(goog) {
  goog.provide('not.this');
  goog.provide();
  goog.require('lib.never2');
}
var got = goog.module.get('mod.a');
var got2 = goog.module.get('mod.a').b.c;
var {got3} = goog.module.get('mod.a');
got = goog.module.get('mod.a');
({got3} = goog.module.get('mod.a'));
lib.a.x = goog.module.get('mod.a');
goog.module.get('mod.a');
goog.module.declareLegacyNamespace();
goog.declareModuleId('some.id');
this.x = 1;
throw 1;
