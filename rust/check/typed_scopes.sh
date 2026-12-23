#!/bin/sh
# typed_scopes.sh JAR FLAGFILE WORK: compares the typed scopes with Java's: every variable, the type
# of every node, the properties of classes and namespaces, and the warnings.
set -e
here=$(cd "$(dirname "$0")" && pwd); mkdir -p "$3/classes"
unset JAVA_TOOL_OPTIONS _JAVA_OPTIONS
javac -nowarn -d "$3/classes" -cp "$1" "$here/DumpTypedScopes.java"
java -Xss1g -cp "$3/classes:$1" com.google.javascript.jscomp.DumpTypedScopes "$2" "$3/java.txt" "$3/externs"
(cd "$here/.." && cargo build --release --quiet)
"$here/../target/release/typed_scopes" "$2" "$3/rust.txt" "$3/externs"
cmp "$3/java.txt" "$3/rust.txt"
echo "same: $(grep -c '^scope ' "$3/rust.txt") scopes, $(grep -c '^! ' "$3/rust.txt") warnings, $(wc -l < "$3/rust.txt") lines"
