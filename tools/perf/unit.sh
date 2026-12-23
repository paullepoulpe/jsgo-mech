#!/bin/bash
# unit.sh TREE: the tests of go/closure, about 8 minutes. Says that they passed, or that there is no result: a run that
# is killed at the time limit prints nothing by itself. Bare `go test` runs out of 16 GB.
. "$(dirname "$0")/env.sh"; cd "$1/go"
GOGC=off GOMEMLIMIT=$LIM timeout ${UNIT_LIMIT:-1500} go test -vet=off -gcflags="jsgomech/closure=-dwarf=false -c=1" -ldflags=-w ./closure 2>&1 | tail -60
r=${PIPESTATUS[0]}; [ $r = 0 ] && echo "UNIT TESTS PASS" || { echo "UNIT TESTS NOT PASSED: exit $r (124: killed at the time limit, no result)"; exit 1; }
