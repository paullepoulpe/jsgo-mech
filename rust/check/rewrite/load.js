goog.loadModule(function(exports) {'use strict'; goog.module('m.loaded'); const s = goog.require('m.single'); exports.z = s; class Q {} exports.Q = Q; return exports; });
goog.loadModule(function(exports) { goog.module('m.loaded2'); const {z, Q} = goog.require('m.loaded'); /** @type {Q} */ exports = z; });
