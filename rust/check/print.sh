#!/bin/sh
# print.sh JAR FLAGFILE WORK: compares what the Rust printer writes with what the Java one does,
# with the options of the command line and with all of them changed.
set -e
here=$(cd "$(dirname "$0")" && pwd); mkdir -p "$3/classes"
unset JAVA_TOOL_OPTIONS
javac -nowarn -d "$3/classes" -cp "$1" "$here/PrintFiles.java"
(cd "$here/.." && cargo build --release --quiet)
bad=0
for o in "500 false false true" "80 true true false"; do
  java -Xss64m -cp "$3/classes:$1" com.google.javascript.jscomp.PrintFiles "$2" "$3/java.out" $o
  "$here/../target/release/printfiles" "$2" "$3/rust.out" $o
  if cmp "$3/java.out" "$3/rust.out"; then echo "same with $o: $(wc -c < "$3/java.out") bytes"; else bad=1; fi
done
exit $bad
