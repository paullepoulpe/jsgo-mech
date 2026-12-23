#!/bin/sh
# typed_scopes.sh JAR FLAGFILE WORK: compares the typed scopes with Java's, before and after the type
# inference and after the check: every variable, the type of every node, the properties of classes and namespaces, and
# the warnings.
set -e
here=$(cd "$(dirname "$0")" && pwd); mkdir -p "$3/classes"
unset JAVA_TOOL_OPTIONS _JAVA_OPTIONS
javac -nowarn -d "$3/classes" -cp "$1" "$here/DumpTypedScopes.java" "$here/DumpNodes.java"
(cd "$here/.." && cargo build --release --quiet)
for infer in "" infer check; do
  java -Xss1g -cp "$3/classes:$1" com.google.javascript.jscomp.DumpTypedScopes "$2" "$3/java$infer.txt" "$3/externs" $infer
  "$here/../target/release/typed_scopes" "$2" "$3/rust$infer.txt" "$3/externs" $infer
  cmp "$3/java$infer.txt" "$3/rust$infer.txt"
  echo "same${infer:+ after $infer}: $(grep -c '^scope ' "$3/rust$infer.txt") scopes, $(grep -c '^! ' "$3/rust$infer.txt") warnings, $(wc -l < "$3/rust$infer.txt") lines"
done
