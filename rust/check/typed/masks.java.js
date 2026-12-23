/** @interface */ class JFace { /** @return {!JFace} */ m() {} /** @param {string} x */ n(x) {} }
/** @implements {JFace} */ class JImpl { /** @return {?JFace} */ m() { return null; } /** @param {?string} x */ n(x) {} }
/** @type {string} */ let jnull = /** @type {?string} */ (null); /** @type {!JFace} */ let jnull2 = null; /** @type {number} */ let jbad = /** @type {?string} */ (null);
/** @param {!JFace} x */ function jf(x) {} jf(null); jf(new JImpl); jf(1);
