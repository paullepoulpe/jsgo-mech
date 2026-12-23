goog.module('m.uselog');
const l = goog.require('m.log'); const {warn, info} = goog.require('m.log');
l.warn(1); warn(1); info(1); l.info(2, null);
