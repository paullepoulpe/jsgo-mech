#!/bin/bash
# count.sh BIN...: objects and bytes allocated in the three stages, exact; BIN is a name in $PERF_WORK/bin.
# PROF=1: also the profiles that allocs.py reads. The logs of the second and third stage must be empty.
. "$(dirname "$0")/env.sh"; cd "$PERF_WORK"
for b in "$@"; do
  a="bin/$b --flagfile=$FLAGS --num_parallel_threads=1"
  JSGO_MEMSTATS=al/$b.c.js $a --segment_of_compilation_to_run=CHECKS --filename_to_save_to=al/$b.c.state >al/$b.c.log 2>&1
  JSGO_MEMSTATS=al/$b.o.js $a --segment_of_compilation_to_run=OPTIMIZATIONS --filename_to_restore_from=al/$b.c.state --filename_to_save_to=al/$b.o.state >al/$b.o.log 2>&1
  JSGO_MEMSTATS=al/$b.f.js $a --segment_of_compilation_to_run=FINALIZATIONS --filename_to_restore_from=al/$b.o.state >al/$b.f.out 2>al/$b.f.log
  if [ -n "$PROF" ]; then
    JSGO_MEM_PROFILE=al/$b.c.mem $a --segment_of_compilation_to_run=CHECKS --filename_to_save_to=al/$b.x.state >/dev/null 2>&1
    JSGO_MEM_PROFILE=al/$b.o.mem $a --segment_of_compilation_to_run=OPTIMIZATIONS --filename_to_restore_from=al/$b.c.state --filename_to_save_to=al/$b.x.state >/dev/null 2>&1
  fi
  for s in o f; do [ -s al/$b.$s.log ] && { echo "$b: stage $s failed or warned, the counts are not valid:"; head -5 al/$b.$s.log; }; done
  rm -f al/$b.*.state
  python3 -I - "$b" <<'P'
import json,sys
b=sys.argv[1]; r=[json.load(open('al/%s.%s.js'%(b,s))) for s in 'cof']
print('%-6s'%b,'  '.join('%s %6.1fM objects %6.2f GB'%(s,x['mallocs']/1e6,x['total_alloc']/1e9) for s,x in zip(('CHE','OPT','FIN'),r)),'| all %.1fM %.2f GB'%(sum(x['mallocs'] for x in r)/1e6,sum(x['total_alloc'] for x in r)/1e9))
P
done
