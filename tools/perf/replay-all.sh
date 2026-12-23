#!/bin/bash
# replay-all.sh [WORKTREE]: the whole post-flip list from the frozen translator output (the eighth flip) to the present
# tree, unattended, with a type check after each step; about an hour. Ends with FULL REPLAY IDENTICAL or the differences.
. "$(dirname "$0")/env.sh"; cd "$REPO"; w=${1:-$PERF_WORK/replay}; export GOCACHE=$PERF_WORK/gocache-replay; mkdir -p "$GOCACHE"
(cd tools/postflip && go build -o "$PERF_WORK/bin/tc" ./reflip/tc) || exit 1
export REAL_GO=$(command -v go) PATH=$REPO/tools/perf/typecheck:$PATH
R=tools/postflip/reflip
tools/postflip/replay-all.sh -base 29432ef63 -noverify -trim -steps $R/steps.txt -overlay $R/patches -toolfix $R/toolfix.sh -check "$PERF_WORK/bin/tc go/closure" -w "$w" || { echo "REPLAY STOPPED"; exit 1; }
diff -rq "$w/go" go && echo "FULL REPLAY IDENTICAL"
