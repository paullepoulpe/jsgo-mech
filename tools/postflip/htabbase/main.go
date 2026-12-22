// Command htabbase is a post-flip step for the handle-table fields of handle classes (rt_ids.go):
// the table keeps, beside each value, the value as the class its flag stands for, so that reading
// it back as that class loads one word and asks the value for no type.
//
//	func (this N) f_set_(v any) { htab_set_(&this.cs_().f, v, is_X(v)) }     (given)
//	func (this N) f_get_() any { return htab_get_(this.cs_().f) }            (given)
//
//	if !(this.cs_().f&1 != 0) { return ... }
//	x = to_X(this.f_get_())                   ->   x = htabAs_[X](this.cs_().f)
//
// and X gets the method htabBase_, promoted to every class that embeds it, with which the table
// takes the word when it makes the value's entry.
//
// Proof obligations, checked here:
//
//   - The flag is is_X of the value stored: f_set_ is the only use of htab_set_ on f and passes
//     is_X(v); so a set flag means that the value has X's as_X method, that is, embeds X.
//   - The read is behind the flag test: a statement before it, in the block around it or one
//     further out in the same function (literal), leaves when the flag of the same field of the
//     same receiver is not set, and nothing between them stores to the field.
//   - to_X(v) is as_X(), which X alone defines and which returns its receiver: the same pointer
//     htabBase_ takes. No other class defines as_X or htabBase_.
//
// usage: htabbase [-n] <dir of package closure>
package main

import (
	"fmt"
	"go/ast"
	"go/types"
	"os"
	"path/filepath"
	"strings"

	"postflip/rw"
)

type column struct {
	getter *types.Func
	field  string // the code's text with the receiver `this`
	class  string
}

func fail(format string, a ...any) {
	fmt.Fprintf(os.Stderr, "htabbase: "+format+"\n", a...)
	os.Exit(1)
}

func main() {
	rw.Load(os.Args[len(os.Args)-1])
	if !rw.HasFunc("htabAs_") {
		fail("the runtime has no htabAs_: nothing written")
	}
	methods := map[string][]*ast.FuncDecl{}
	for _, f := range rw.Files {
		for _, d := range f.Decls {
			if fd, ok := d.(*ast.FuncDecl); ok && fd.Recv != nil && fd.Body != nil {
				methods[fd.Name.Name] = append(methods[fd.Name.Name], fd)
			}
		}
	}
	if len(methods["htabBase_"]) > 0 {
		fmt.Fprintln(os.Stderr, "htabbase: a class has htabBase_ already: nothing to do")
		return
	}
	// the setters
	cols := map[*types.Func]*column{}
	for _, id := range rw.UsesOf[rw.Pkg.Scope().Lookup("htab_set_")] {
		if !strings.HasPrefix(filepath.Base(rw.Fset.Position(id.Pos()).Filename), "g_") {
			continue
		}
		c, ok := rw.Parent[id].(*ast.CallExpr)
		if !ok || len(c.Args) != 3 {
			fail("htab_set_ used otherwise at %v", rw.Fset.Position(id.Pos()))
		}
		flag, fc := rw.CallName(c.Args[2])
		if fc == nil || !strings.HasPrefix(flag, "is_") || rw.Text(fc.Args[0]) != rw.Text(c.Args[1]) {
			fmt.Fprintf(os.Stderr, "  left: a flag that is not is_X of the value (%v)\n", rw.Fset.Position(id.Pos()))
			continue
		}
		var fd *ast.FuncDecl
		for p := ast.Node(c); fd == nil; p = rw.Parent[p] {
			fd, _ = p.(*ast.FuncDecl)
		}
		get := strings.TrimSuffix(fd.Name.Name, "_set_") + "_get_"
		recv := rw.Text(fd.Recv.List[0].Type)
		field := strings.TrimPrefix(rw.Text(c.Args[0]), "&")
		x := flag[3:]
		as := methods["as_"+x]
		if len(as) != 1 || rw.Text(as[0].Recv.List[0].Type) != "*"+x || rw.Text(as[0].Body) != "{ return this }" {
			fail("as_%s is not one method that returns its receiver", x)
		}
		for _, g := range methods[get] {
			if rw.Text(g.Recv.List[0].Type) != recv {
				continue
			}
			if len(g.Body.List) != 1 || rw.Text(g.Body.List[0]) != "return htab_get_("+field+")" {
				fail("%s does not read %s", get, field)
			}
			fn := rw.Info.Defs[g.Name].(*types.Func)
			if cols[fn] != nil {
				fail("%s: two setters", get)
			}
			cols[fn] = &column{fn, field, x}
		}
	}
	n := 0
	classes := map[string]bool{}
	for fn, col := range cols {
		for _, id := range rw.UsesOf[fn] {
			sel := rw.Parent[id].(*ast.SelectorExpr)
			call, ok := rw.Parent[sel].(*ast.CallExpr)
			if !ok {
				continue
			}
			conv, ok := rw.Up(call).(*ast.CallExpr)
			if !ok {
				continue
			}
			if name, _ := rw.CallName(conv); name != "to_"+col.class || !rw.Pure(sel.X) {
				continue
			}
			code := strings.Replace(col.field, "this.", rw.Text(sel.X)+".", 1)
			if !guarded(conv, code) {
				fmt.Fprintf(os.Stderr, "  left: a read without the flag's test before it (%v)\n", rw.Fset.Position(conv.Pos()))
				continue
			}
			n++
			classes[col.class] = true
			rw.Rewrite[conv] = func() string { return "htabAs_[" + col.class + "](" + code + ")" }
		}
	}
	for x := range classes {
		as := methods["as_"+x][0]
		rw.Rewrite[as] = func() string {
			return rw.RenderChildren(as) + "\n\n// htabBase_ is this object as the table of distinct values keeps it beside its entry (rt_ids.go).\n" +
				"func (this *" + x + ") htabBase_() htabPtr_ { return htabPtrOf_(this) }"
		}
	}
	fmt.Fprintf(os.Stderr, "htabbase: %d reads, %d classes\n", n, len(classes))
	if n > 0 && os.Args[1] != "-n" {
		fmt.Fprintf(os.Stderr, "htabbase: files changed: %d\n", rw.SaveChecked())
	}
}

// guarded: a statement before the one that e is in leaves when code's flag is not set.
func guarded(e ast.Node, code string) bool {
	for n := e; ; n = rw.Parent[n] {
		switch n.(type) {
		case nil, *ast.FuncLit, *ast.FuncDecl:
			return false
		}
		b, ok := rw.Parent[n].(*ast.BlockStmt)
		if !ok {
			continue
		}
		for i, s := range b.List {
			if ast.Node(s) != n || i == 0 {
				continue
			}
			f, ok := b.List[i-1].(*ast.IfStmt) // directly before: nothing between
			if ok && f.Init == nil && f.Else == nil && rw.Text(f.Cond) == "!("+code+"&1 != 0)" && len(f.Body.List) > 0 {
				_, ok = f.Body.List[len(f.Body.List)-1].(*ast.ReturnStmt)
				return ok
			}
		}
	}
}
