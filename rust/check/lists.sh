#!/bin/sh
# lists.sh BASE.JS WORK: the lists of files for after.sh. ps.txt, pc.txt: check/passes in one chunk and in several;
# es.txt: check/es5; op.txt: check/optimize.
cd "$(dirname "$0")/.." || exit 2
F='--compilation_level=ADVANCED
--language_in=ECMASCRIPT_NEXT
--language_out=ECMASCRIPT5
--use_types_for_optimization'
list() { echo "--js=$1"; ls check/$2/*.js | sed "s,^,--js=$PWD/,"; echo "$F"; }
list "$1" passes > "$2/ps.txt"; list "$1" es5 > "$2/es.txt"; list "$1" optimize > "$2/op.txt"
{ cat "$2/ps.txt"; echo "--chunk=base:1"; i=0; for f in check/passes/*.js; do i=$((i+1)); echo "--chunk=c$i:1:base"; done; } > "$2/pc.txt"
