goog.module('m.log');
function warn(x, loc = goog.callerLocation()) {}
exports = {warn}; warn(2);
function info(x, loc = goog.callerLocation()) {}
exports.info = info;
/** @export */ exports.kept = 1;
/** @export */ class Kept { /** @export */ m() {} }
