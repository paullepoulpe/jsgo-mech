#!/bin/sh
# after.sh JAR WORK PASS FLAGFILE [lines]: compares the tree after a pass with Java's. Exit code 0: the same.
cd "$(dirname "$0")/.." || exit 2
unset JAVA_TOOL_OPTIONS _JAVA_OPTIONS
J=$1 W=$2 P=$3 F=$4
mkdir -p "$W/classes"; rm -f "$W/aj.txt" "$W/ar.txt"
D=com.google.javascript.jscomp
[ -e "$W/externs/list" ] || {
  javac -nowarn -d "$W/classes" -cp "$J" check/DumpTypedScopes.java check/DumpNodes.java 2>&1 | grep -v "^Note\|^warning"
  : > "$W/empty.js"; echo "--js=$W/empty.js" > "$W/empty.txt"
  java -Xss1g -cp "$W/classes:$J" $D.DumpTypedScopes "$W/empty.txt" "$W/x.txt" "$W/externs"
}
javac -nowarn -d "$W/classes" -cp "$J" check/DumpAfter.java check/DumpNodes.java 2>&1 | grep -v "^Note\|^warning"
java -Xss1g -Xmx10g -cp "$W/classes:$J" $D.DumpAfter "$P" "$W/aj.txt" --flagfile="$F" 2>&1 |
  grep -v "WARNING\|^ \|^$" | tail -6 | cut -c1-300
[ -z "$(find src data -newer target/release/jsgo -name "*.*" | head -1)" ] || { echo "the build is old"; exit 2; }
timeout 60 target/release/jsgo --builtin_externs="$W/externs" --flagfile="$F" --stop_after="$P" --dump="$W/ar.txt" 2>&1 | head -8
diff "$W/aj.txt" "$W/ar.txt" > "$W/ad.txt" && { echo "same after $P: $(wc -l < "$W/ar.txt") lines"; exit 0; }
echo "$(grep -c '^[<>]' "$W/ad.txt") lines differ after $P"; head -"${5:-40}" "$W/ad.txt" | cut -c1-260
exit 1
