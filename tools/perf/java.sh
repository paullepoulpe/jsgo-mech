#!/bin/sh
# java.sh CLASSPATH FLAGS...: the Java compiler as gast.py runs it. Make one script for each tree, for instance
#   stock:     exec tools/perf/java.sh .cache/closure-unshaded.jar "$@"
#   pre-flip:  exec tools/perf/java.sh .cache/build/main:.cache/build/stock-libs.jar "$@"      (tools/gate0/build.sh made them)
cp=$1; shift
exec env -u JAVA_TOOL_OPTIONS -u _JAVA_OPTIONS -u JDK_JAVA_OPTIONS java -Xmx12g -Xss8m -cp "$cp" com.google.javascript.jscomp.CommandLineRunner "$@"
