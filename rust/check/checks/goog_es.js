import * as star from './x.js';
import def from './y.js';
import {one, two as three} from './z.js';
goog.declareModuleId('es.id');
const A = goog.require('lib.a');
let B = goog.require('lib.a.b');
var C = goog.requireType('lib.late');
var D = goog.forwardDeclare('lib.late');
const E1 = goog.require('es.id2');
const {x: {y}} = goog.require('lib.a');
goog.require('lib.a');
star.x = 1; star['x'] = 2; star.x.y = 3; star.x++; [star.z] = [1];
def = 1; one = 1; three = 2; three++; [three] = [1]; ({a: one} = {}); def.x = 1;
for (one of []) {}
{ let one; one = 1; }
function f(def) { def = 1; star.y = 1; }
this.x = 1;
export {A};
export const q = () => this;
function g() { return this; }
