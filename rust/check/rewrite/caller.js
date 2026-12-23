/** @const */ goog.callerLocation = function() { return null; };
goog.callerLocationIdInternalDoNotCallOrElse = function(s) { return s; };
function log(msg, loc = goog.callerLocation()) {}
function log2(msg, x = 1, loc = goog.callerLocation()) {}
log('a'); log(); log('a', null); log('a', undefined);
{ log2(1, 2); (function() { log('in'); function log(x) {} })(); }
use3(function(l = goog.callerLocation()) {}); function use3(x) {}
var ns3 = {}; ns3.f = function named(a, l = goog.callerLocation()) { named(1); };
var alias3 = goog.callerLocation; goog.callerLocation();
function pat({loc = goog.callerLocation()}) {} function pat2([loc = goog.callerLocation()]) {}
