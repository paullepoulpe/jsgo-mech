#!/bin/sh
# types.sh JAR FLAGFILE WORK [MOST PAIRS]: compares what the type system says with Java's.
set -e
here=$(cd "$(dirname "$0")" && pwd); mkdir -p "$3/classes"
unset JAVA_TOOL_OPTIONS
javac -nowarn -d "$3/classes" -cp "$1" "$here/DumpTypes.java"
java -Xss1g -cp "$3/classes:$1" com.google.javascript.jscomp.DumpTypes "$2" "$3/java.txt" "${4:-2000}" "${5:-100000}"
(cd "$here/.." && cargo build --release --quiet)
"$here/../target/release/types" "$2" "$3/rust.txt" "${4:-2000}" "${5:-100000}"
cmp "$3/java.txt" "$3/rust.txt"
echo "same: $(head -1 "$3/rust.txt"), $(wc -l < "$3/rust.txt") lines"
