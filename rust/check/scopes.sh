#!/bin/sh
# scopes.sh JAR FLAGFILE WORK: compares the scopes, and the variable of every name, with Java's.
# All files are one program.
set -e
here=$(cd "$(dirname "$0")" && pwd); mkdir -p "$3/classes"
unset JAVA_TOOL_OPTIONS
javac -nowarn -d "$3/classes" -cp "$1" "$here/DumpScopes.java"
java -Xss64m -cp "$3/classes:$1" com.google.javascript.jscomp.DumpScopes "$2" "$3/java.txt"
(cd "$here/.." && cargo build --release --quiet)
"$here/../target/release/scopes" "$2" "$3/rust.txt"
cmp "$3/java.txt" "$3/rust.txt"
echo "same: $(grep -c '^scope ' "$3/rust.txt") scopes, $(grep -vc '^scope \|^end$\|^again ' "$3/rust.txt") names, $(grep -c '^again ' "$3/rust.txt") second declarations"
