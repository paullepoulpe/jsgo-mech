goog.provide('lib.late');
goog.provide('mod.Upper');
goog.provide('lib.x');
goog.provide('lib.l');
goog.provide('lib.v');
goog.provide('lib.fd');
goog.provide('lib.bare');
goog.provide('single');
goog.provide('lib.single');
goog.provide('all$2etoggles');
goog.require('all$2etoggles');
goog.loadModule(function(exports) {
  'use strict';
  goog.module('not.a.bundle');
  return exports;
});
goog.loadModule(function(exports) {
  goog.module('bundle.a');
  goog.module.declareLegacyNamespace();
  const A = goog.require('lib.a');
  const B = goog.require('bundle.b');
  lib.a.x; bundle.a.x;
  goog.module.get('lib.a');
  this.y = 1;
  /** @export */ exports.x = 1;
  /** @export */ function f() {}
  if (A) { exports.y = 1; }
  throw 1;
  return exports;
});
lib.a.x;
goog.loadModule(function(exports) {
  goog.module('bundle.b');
  goog.require('bundle.a');
  exports = {};
  return exports;
});
goog.module.get('bundle.b');
goog.require('lib.a');
