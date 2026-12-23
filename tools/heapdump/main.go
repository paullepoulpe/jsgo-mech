// heapdump says who keeps memory alive, from a dump of runtime/debug.WriteHeapDump.
//
//	JSGO_HEAP_DUMP=x.dump go/bin/mech ...            # a build with -tags jsgo_measure
//	go tool nm BINARY > x.nm
//	heapdump x.dump x.nm                             # bytes by the root that reaches them first
//	heapdump x.dump x.nm -root idleCfa_              # what one root reaches, by allocation site
//	heapdump x.dump x.nm -site 'AbstractVar'         # shortest paths from a root to objects made at a site
//
// Sites are known for sampled objects only: set JSGO_MEM_PROFILE as well.
package main

import (
	"bufio"
	"encoding/binary"
	"fmt"
	"io"
	"os"
	"sort"
	"strings"
)

type object struct {
	addr, size uint64
	ptrs       []uint64
	site       string
	from       int // the object that reaches it first; fromRoot or unseen
	root       string
	depth      int
}

const (
	unseen   = -1
	fromRoot = -2
)

type root struct {
	name string
	to   uint64
}

type symbol struct {
	addr uint64
	name string
}

var (
	in      *bufio.Reader
	objects []object
	roots   []root
	symbols []symbol
)

func check(err error) {
	if err != nil {
		fmt.Fprintln(os.Stderr, "heapdump:", err)
		os.Exit(1)
	}
}

func num() uint64 {
	x, err := binary.ReadUvarint(in)
	check(err)
	return x
}

func skip(n int) {
	for ; n > 0; n-- {
		num()
	}
}

func bytesOf() []byte {
	b := make([]byte, num())
	_, err := io.ReadFull(in, b)
	check(err)
	return b
}

// pointers reads the list of pointer fields of a piece of memory, and calls f with each that is set.
func pointers(mem []byte, f func(offset, to uint64)) {
	for num() != 0 {
		o := num()
		if int(o)+8 <= len(mem) {
			if p := binary.LittleEndian.Uint64(mem[o:]); p != 0 {
				f(o, p)
			}
		}
	}
}

func symbolAt(a uint64) string {
	i := sort.Search(len(symbols), func(i int) bool { return symbols[i].addr > a })
	if i == 0 {
		return "?"
	}
	return fmt.Sprintf("%s+%d", symbols[i-1].name, a-symbols[i-1].addr)
}

// find is the index of the object that p points into, or -1.
func find(p uint64) int {
	i := sort.Search(len(objects), func(i int) bool { return objects[i].addr > p }) - 1
	if i >= 0 && p < objects[i].addr+objects[i].size {
		return i
	}
	return -1
}

func readSymbols(file string) {
	f, err := os.Open(file)
	check(err)
	defer f.Close()
	for s := bufio.NewScanner(f); s.Scan(); {
		p := strings.SplitN(strings.TrimSpace(s.Text()), " ", 3)
		var a uint64
		if len(p) == 3 && strings.Contains("dDbB", p[1]) {
			fmt.Sscanf(p[0], "%x", &a)
			symbols = append(symbols, symbol{a, p[2]})
		}
	}
	sort.Slice(symbols, func(i, j int) bool { return symbols[i].addr < symbols[j].addr })
}

// readDump reads the records that runtime/heapdump.go writes.
func readDump(file string) {
	f, err := os.Open(file)
	check(err)
	defer f.Close()
	in = bufio.NewReaderSize(f, 1<<20)
	in.ReadString('\n')
	stacks := map[uint64]string{}
	samples := map[uint64]uint64{}
	for {
		switch tag := num(); tag {
		case 0: // the end
			sort.Slice(objects, func(i, j int) bool { return objects[i].addr < objects[j].addr })
			for a, b := range samples {
				if i := find(a); i >= 0 {
					objects[i].site = stacks[b]
				}
			}
			return
		case 1: // an object
			o := object{addr: num(), from: unseen}
			mem := bytesOf()
			o.size = uint64(len(mem))
			pointers(mem, func(_, to uint64) { o.ptrs = append(o.ptrs, to) })
			objects = append(objects, o)
		case 2: // another root
			name := string(bytesOf())
			roots = append(roots, root{"other:" + name, num()})
		case 3: // a type
			skip(2)
			bytesOf()
			skip(1)
		case 4: // a goroutine
			skip(8)
			bytesOf()
			skip(4)
		case 5: // a stack frame
			skip(3)
			mem := bytesOf()
			skip(3)
			name := string(bytesOf())
			pointers(mem, func(_, to uint64) { roots = append(roots, root{"stack:" + name, to}) })
		case 6: // parameters
			skip(4)
			bytesOf()
			bytesOf()
			skip(1)
		case 7, 11: // finalizers
			skip(5)
		case 8: // an itab
			skip(2)
		case 9: // a thread
			skip(3)
		case 10: // memory statistics
			skip(24 + 256 + 1)
		case 12, 13: // package variables
			base, mem := num(), bytesOf()
			pointers(mem, func(o, to uint64) { roots = append(roots, root{symbolAt(base + o), to}) })
		case 14: // a defer
			skip(7)
		case 15: // a panic
			skip(6)
		case 16: // an allocation site
			b := num()
			skip(1)
			var names []string
			for n := num(); n > 0; n-- {
				name := string(bytesOf())
				bytesOf()
				skip(1)
				if !strings.HasPrefix(name, "runtime.") && len(names) < 12 {
					name = strings.ReplaceAll(strings.ReplaceAll(name, "jsgomech/closure.", ""), "go.shape.", "")
					names = append(names, name)
				}
			}
			skip(2)
			stacks[b] = strings.Join(names, " < ")
		case 17: // a sampled object
			a := num()
			samples[a] = num()
		default:
			check(fmt.Errorf("unknown record %d", tag))
		}
	}
}

// walk goes breadth first from all roots, and returns the objects reached, nearest first.
func walk() []int {
	var queue []int
	for _, r := range roots {
		if i := find(r.to); i >= 0 && objects[i].from == unseen {
			objects[i].from, objects[i].root = fromRoot, r.name
			queue = append(queue, i)
		}
	}
	for at := 0; at < len(queue); at++ {
		o := &objects[queue[at]]
		for _, p := range o.ptrs {
			if i := find(p); i >= 0 && objects[i].from == unseen {
				objects[i].from, objects[i].root, objects[i].depth = queue[at], o.root, o.depth+1
				queue = append(queue, i)
			}
		}
	}
	return queue
}

func cut(s string) string { return s[:min(len(s), 300)] }

func printLargest(bytes map[string]uint64, n int) {
	var names []string
	for name := range bytes {
		names = append(names, name)
	}
	sort.Slice(names, func(i, j int) bool { return bytes[names[i]] > bytes[names[j]] })
	for _, name := range names[:min(n, len(names))] {
		fmt.Printf("%8.1f MB  %s\n", float64(bytes[name])/1e6, name)
	}
}

func main() {
	if len(os.Args) != 3 && len(os.Args) != 5 {
		fmt.Fprintln(os.Stderr, "usage: heapdump DUMP NM [-root NAME | -site NAME]")
		os.Exit(2)
	}
	readSymbols(os.Args[2])
	readDump(os.Args[1])
	reached := walk()
	fmt.Println(len(objects), "objects,", len(reached), "reached,", len(roots), "roots")
	bytes := map[string]uint64{}
	switch {
	case len(os.Args) == 3:
		for _, i := range reached {
			bytes[objects[i].root] += objects[i].size
		}
		printLargest(bytes, 30)
	case os.Args[3] == "-root":
		for _, i := range reached {
			if o := &objects[i]; strings.Contains(o.root, os.Args[4]) {
				bytes[fmt.Sprintf("%d deep: %s", o.depth, cut(o.site))] += o.size
			}
		}
		printLargest(bytes, 20)
	case os.Args[3] == "-site":
		n := 0
		for _, i := range reached {
			if !strings.Contains(objects[i].site, os.Args[4]) {
				continue
			}
			if n++; n > 12 {
				continue
			}
			for ; ; i = objects[i].from {
				fmt.Printf("  %d B  %s\n", objects[i].size, cut(objects[i].site))
				if objects[i].from == fromRoot {
					break
				}
			}
			fmt.Printf("  held by %s\n\n", objects[i].root)
		}
		fmt.Println(n, "objects of this site")
	}
}
