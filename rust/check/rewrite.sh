#!/bin/sh
# rewrite.sh JAR FLAGFILE WORK: compares the trees after ClosureRewriteModule with Java's: every
# node, its type and its comment, and the warnings of the pass and of the checks that run after it;
# then goog.callerLocation, the global names with their uses, @define, @export and the names in the types of the externs.
set -e
here=$(cd "$(dirname "$0")" && pwd); mkdir -p "$3/classes"
unset JAVA_TOOL_OPTIONS _JAVA_OPTIONS
javac -nowarn -d "$3/classes" -cp "$1" "$here/DumpTypedScopes.java" "$here/DumpNodes.java"
(cd "$here/.." && cargo build --release --quiet)
java -Xss1g -Xmx10g -cp "$3/classes:$1" com.google.javascript.jscomp.DumpTypedScopes "$2" "$3/java-rw.txt" "$3/externs" rewrite
"$here/../target/release/typed_scopes" "$2" "$3/rust-rw.txt" "$3/externs" rewrite
cmp "$3/java-rw.txt" "$3/rust-rw.txt"
echo "same: $(wc -l < "$3/rust-rw.txt") lines, $(grep -c '^! ' "$3/rust-rw.txt") warnings"
