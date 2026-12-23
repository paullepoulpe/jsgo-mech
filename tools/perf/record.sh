#!/bin/bash
# record.sh N "what it does" [TOOL]: commits the changes under go/ as post-flip step N, adds its lines to reflip/steps.txt,
# and replays it from the tree before it. With TOOL the change is what tools/postflip/TOOL wrote and is
# replayed by running it; without, it is kept as a patch: the runtime, and the few edits that no tool makes.
set -e; . "$(dirname "$0")/env.sh"; cd "$REPO"; N=$1 D=$2 T=$3; R=tools/postflip/reflip
[ -z "$(git ls-files -oi --exclude-standard go)" ] || { echo "an ignored file under go/: name it rt_*.go"; exit 1; }
base=$(git rev-parse HEAD); git add -A go tools
if [ -n "$T" ]; then kind="step $N: $T"; else kind="step $N (runtime and manual)"; fi
git commit -q -m "postflip $kind: $D"; c=$(git log -1 --format=%h)
{ echo "# $N. postflip $kind: $D"
  if [ -n "$T" ]; then printf '%s tools %s\n%s run t %s && f\n' $c $c $c "$T"; else
    git show "$c" --no-color --format= -- go > "$R/patches/$N-$c-manual.patch"; echo "$c patch $N-$c-manual.patch"; fi; } > "$PERF_WORK/s.txt"
cat "$PERF_WORK/s.txt" >> "$R/steps.txt"; git add -A tools; git commit -q -m "reflip: record step $N"
w=$(mktemp -d); trap 'rm -rf "$w"' EXIT; git archive "$base" go | tar x -C "$w"; git archive HEAD tools | tar x -C "$w"
if [ -n "$T" ]; then (cd "$w/tools/postflip" && go run "./$T" ../../go/closure >/dev/null && gofmt -w ../../go/closure/g_*.go)
else (cd "$w" && patch -p1 -s < "$REPO/$R/patches/$N-$c-manual.patch"); fi
diff -rq "$w/go" go && echo "REPLAY IDENTICAL" || { echo "REPLAY DIFFERS: do not push"; exit 1; }
