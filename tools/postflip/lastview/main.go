// Command lastview is a post-flip step: the last element of a list that is a Go slice is read and
// removed in the slice, not through a view of it made for the call.
//
//	SequencedCollection_getLastT_[T](slicePtrViewT_(c, p))      ->   sliceGetLast_(*p)
//	SequencedCollection_removeLastT_[T](slicePtrViewT_(c, p))   ->   sliceRemoveLast_(p)
//
// The runtime's functions throw the same exceptions (NoSuchElementException for an empty list, a
// NullPointerException for a null one). A site in another form is left.
//
// usage: lastview [-n] <dir of package closure>
package main

import (
	"fmt"
	"go/ast"
	"os"
	"path/filepath"
	"strings"

	"postflip/rw"
)

func main() {
	rw.Load(os.Args[len(os.Args)-1])
	n := 0
	for _, f := range rw.Files {
		if !strings.HasPrefix(filepath.Base(rw.Fset.Position(f.Pos()).Filename), "g_") {
			continue
		}
		ast.Inspect(f, func(x ast.Node) bool {
			e, ok := x.(ast.Expr)
			if !ok {
				return true
			}
			name, c := rw.CallName(e)
			if c == nil || x != ast.Node(c) || len(c.Args) != 1 {
				return true
			}
			to := ""
			switch {
			case strings.HasPrefix(name, "SequencedCollection_getLastT_["):
				to = "sliceGetLast_(*"
			case strings.HasPrefix(name, "SequencedCollection_removeLastT_["):
				to = "sliceRemoveLast_("
			}
			view, v := rw.CallName(c.Args[0])
			if to == "" || view != "slicePtrViewT_" || len(v.Args) != 2 {
				return true
			}
			n++
			rw.Rewrite[c] = func() string { return to + rw.Render(v.Args[1]) + ")" }
			return true
		})
	}
	fmt.Fprintf(os.Stderr, "lastview: %d calls\n", n)
	if n > 0 && os.Args[1] != "-n" {
		fmt.Fprintf(os.Stderr, "lastview: files changed: %d\n", rw.SaveChecked())
	}
}
