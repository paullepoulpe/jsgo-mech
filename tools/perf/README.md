# How a step of docs/PLAN-2X.md is made, checked and timed

Set `PERF_WORK` to a directory outside of the repository (default `../perf-work`), and make the input once:

    python3 tools/perf/flags.py <jsgo>/.cache/bench-inputs/googleapis-bench/flags.txt 1800 $PERF_WORK/f1800.txt

**1. Find what to remove.** On a binary that was counted with profiles:

    tools/perf/build.sh . $PERF_WORK/bin/before
    PROF=1 tools/perf/count.sh before
    python3 tools/perf/allocs.py before c 40            # objects in CHECKS, by program method (o: OPTIMIZATIONS)
    python3 tools/perf/allocs.py before o 40 bytes      # the same by size

Memory that stays, not only memory that is made: `JSGO_HEAP_DUMP=x.dump` and tools/heapdump.

**2. Decide where the change belongs**, in this order: a rule of the translator (tools/j2go); a tool that rewrites all
of go/closure (tools/postflip/<tool>, with a test); the runtime (go/closure/rt_*.go); an edit by hand. *Less work* is
always a prep patch in java/ first: it passes `tools/gate0/gate.sh`, Java is no slower with it, and Go gets it as a
port, method for method, until the next flip translates it.

**3. Check it**, on a copy of the tree while another build runs, never two builds at a time in 16 GB:

    (cd tools/postflip && go build -o $PERF_WORK/bin/tc ./reflip/tc); $PERF_WORK/bin/tc COPY/go/closure     # types, seconds
    tools/perf/build.sh COPY $PERF_WORK/bin/smoke fast && tools/perf/gate.sh smoke COPY fast      # 6 minutes

**4. Record it:** `tools/perf/record.sh N "what it does" [TOOL]` commits it, adds it to steps.txt and replays it.

**5. Gate and time it:**

    tools/perf/build.sh . $PERF_WORK/bin/after && tools/perf/gate.sh after .        # 20 minutes; must end GATE PASSED
    tools/perf/count.sh after
    python3 tools/perf/gast.py $PERF_WORK/f1800.txt 5 before=$PERF_WORK/bin/before after=$PERF_WORK/bin/after

gast.py runs the binaries in turns; compare only within a round, on a machine that does nothing else. For a milestone
give it stock Java and pre-flip Java (java.sh) before the binary. All outputs must have one hash.

**Before a new flip, and now and then:** `tools/perf/replay-all.sh` replays every step from the frozen output of the
translator. A step is worth nothing if it cannot be replayed.
