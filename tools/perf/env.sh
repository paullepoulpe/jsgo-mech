# Sourced by the scripts here. PERF_WORK holds binaries, states, profiles and logs (about 3 GB).
REPO=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
export PERF_WORK=${PERF_WORK:-$REPO/../perf-work}
mkdir -p "$PERF_WORK"/{bin,al,logs,work}
FLAGS=${FLAGS:-$PERF_WORK/f1800.txt}
# The compiler of go/closure, one package, needs up to 13 GB: with 16 GB nothing else may run beside it.
LIM=${LIM:-13300MiB}
