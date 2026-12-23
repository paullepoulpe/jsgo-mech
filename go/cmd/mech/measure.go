//go:build jsgo_measure

package main

import (
	"fmt"
	"os"
	"runtime"
	"runtime/debug"
	"runtime/pprof"

	"jsgomech/closure"
)

// The measuring hooks, only in a build with the tag jsgo_measure. The ordinary build does not
// name the heap profiler, so it is linked with it off and changes no setting of the Go runtime.
//
// Each hook writes a file when the program exits:
//   JSGO_MEMSTATS=<file>     runtime.MemStats totals as one line of JSON
//   JSGO_MEM_PROFILE=<file>  pprof allocation profile (every 4096 bytes sampled; read it with
//                            `go tool pprof -sample_index=alloc_objects`)
//   JSGO_HEAP_DUMP=<file>    what is alive at the end, for tools/heapdump
//   JSGO_CPU_PROFILE=<file>  pprof CPU profile

func init() { closure.Measure_ = measureHooks }

func measureHooks() {
	// Naming the profiler makes the linker keep its default sampling (one stack for every 512 kB
	// allocated); the build that is measured is the one without it.
	runtime.MemProfileRate = 0
	if f := os.Getenv("JSGO_MEMSTATS"); f != "" {
		stop := closure.FlushStd_
		closure.FlushStd_ = func() {
			var m runtime.MemStats
			runtime.ReadMemStats(&m)
			os.WriteFile(f, []byte(fmt.Sprintf("{\"mallocs\":%d,\"total_alloc\":%d,\"num_gc\":%d,\"pause_total_ns\":%d,\"gc_cpu_fraction\":%g,\"heap_sys\":%d,\"heap_alloc\":%d}\n",
				m.Mallocs, m.TotalAlloc, m.NumGC, m.PauseTotalNs, m.GCCPUFraction, m.HeapSys, m.HeapAlloc)), 0644)
			stop()
		}
	}
	if f := os.Getenv("JSGO_MEM_PROFILE"); f != "" {
		runtime.MemProfileRate = 4096
		stop := closure.FlushStd_
		closure.FlushStd_ = func() {
			if out, err := os.Create(f); err == nil {
				runtime.GC() // the profile holds what was allocated before the last collection only
				pprof.Lookup("allocs").WriteTo(out, 0)
				out.Close()
			}
			stop()
		}
	}
	if f := os.Getenv("JSGO_HEAP_DUMP"); f != "" {
		stop := closure.FlushStd_
		closure.FlushStd_ = func() {
			if out, err := os.Create(f); err == nil {
				runtime.GC()
				debug.WriteHeapDump(out.Fd())
				out.Close()
			}
			stop()
		}
	}
	if f := os.Getenv("JSGO_CPU_PROFILE"); f != "" {
		out, err := os.Create(f)
		if err == nil {
			pprof.StartCPUProfile(out)
			stop := closure.FlushStd_
			closure.FlushStd_ = func() { pprof.StopCPUProfile(); out.Close(); stop() }
		}
	}
}
