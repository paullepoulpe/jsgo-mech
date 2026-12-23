import def, {named as local, other} from './module.js'; import * as star from './es.js'; import {named as local2} from './es.js';
local = 1; def++; star.x; star = 2; export {local as outside, other}; export {foo as bar} from './x.js'; export default function() {}
export let exported = 1; export const exportedConst = lateExport; export class Exported {} export function exportedFn() { return exportedFn; } let lateExport; let notExported = 1;
