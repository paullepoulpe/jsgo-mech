#!/bin/bash
# build.sh TREE OUT [fast]: builds cmd/mech of TREE with the measuring hooks (go/cmd/mech/measure.go), about 8 minutes;
# fast: without optimization, about 3, for smoke.sh. The memory limit is the compiler's; the binary has no setting changed.
. "$(dirname "$0")/env.sh"; out=$(realpath -m "$2"); cd "$1/go"
if [ "$3" = fast ]; then gc=120 lim=11GiB flags="-N -l -c=4"; else gc=off lim=$LIM flags="-c=1"; fi
GOGC=$gc GOMEMLIMIT=$lim go build -tags jsgo_measure -ldflags=-w -gcflags="jsgomech/closure=-dwarf=false $flags" -o "$out" ./cmd/mech && echo "BUILT $out"
