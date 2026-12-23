#!/bin/sh
# check.sh JAR FLAGFILE WORK: compares the trees of the Rust parser with those of the Java one.
set -e
here=$(cd "$(dirname "$0")" && pwd); mkdir -p "$3/classes"
unset JAVA_TOOL_OPTIONS
javac -nowarn -d "$3/classes" -cp "$1" "$here/DumpNodes.java"
java -Xss64m -cp "$3/classes:$1" com.google.javascript.rhino.DumpNodes "$2" "$3/java.txt"
(cd "$here/.." && cargo build --release --quiet)
"$here/../target/release/dump" "$2" "$3/rust.txt"
python3 -I "$here/diff.py" "$3/java.txt" "$3/rust.txt"
