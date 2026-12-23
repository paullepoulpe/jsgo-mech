#!/bin/sh
# checks.sh JAR FLAGFILE WORK: compares the checks before the types with Java's: every warning, and
# what they leave for the passes after them.
set -e
here=$(cd "$(dirname "$0")" && pwd); mkdir -p "$3/classes"
unset JAVA_TOOL_OPTIONS _JAVA_OPTIONS
javac -nowarn -d "$3/classes" -cp "$1" "$here/DumpNodes.java" "$here/DumpChecks.java"
(cd "$here/.." && cargo build --release --quiet)
java -Xss1g -cp "$3/classes:$1" com.google.javascript.jscomp.DumpChecks "$2" "$3/java-checks.txt" "$3/externs"
"$here/../target/release/checks" "$2" "$3/rust-checks.txt" "$3/externs"
# Unordered: Java's order is the one of its strings.
LC_ALL=C sort "$3/java-checks.txt" > "$3/a.txt"; LC_ALL=C sort "$3/rust-checks.txt" > "$3/b.txt"
cmp "$3/a.txt" "$3/b.txt"
echo "same: $(grep -c '^! ' "$3/b.txt") warnings, $(wc -l < "$3/b.txt") lines"
