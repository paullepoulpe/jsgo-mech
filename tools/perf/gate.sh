#!/bin/bash
# gate.sh BIN TREE [fast]: the four byte comparisons of BIN (a name in $PERF_WORK/bin) against the stock release, then the
# tests of TREE's go/closure. fast: three comparisons and no tests, for a build that is not optimized.
# .cache of the repository must have what tools/gate0/build.sh and fetch.sh put there.
here=$(cd "$(dirname "$0")" && pwd); . "$here/env.sh"; cd "$REPO"
for p in "checks bundle" advanced $([ "$3" = fast ] || echo downlevel); do
  python3 -I tools/gate0/e2e.py --go "$PERF_WORK/bin/$1" $p 2>&1 | grep "MATCH\|DIFF"
done | tee "$PERF_WORK/logs/gate-$1.log"
n=$(grep -c ': MATCH' "$PERF_WORK/logs/gate-$1.log"); want=4; [ "$3" = fast ] && want=3
[ "$n" = $want ] || { echo "GATE FAILED: $n of $want match"; exit 1; }
[ "$3" = fast ] || "$here/unit.sh" "$(realpath "$2")" || { echo "GATE FAILED"; exit 1; }
echo "GATE PASSED"
