// Command slabs is a post-flip step: the objects of classes made in bulk come from blocks of
// objects instead of one allocation each (the listed classes: classes.txt beside this file).
//
//	func new_X(args) *X {                    func new_X(args) *X {
//		this := &X{}               ->            this := X_slab_.next()
//		...                                      ...
//
//	func (this *O[K]) m() {                  func (this *O[K]) m() {
//		... new_X[K](args) ...     ->            ... place_new_X[K](this.slab_X_.next(), args) ...
//
// next() (rt_slab.go) is the address of the next element of a block that nothing has used:
// zeroed memory of the class that no other call has returned, which is what &X{} is.
//
// Proof obligations, checked here:
//
//   - new_X is `this := &X{}; ...; return this`, with `this` not assigned again and no func
//     literal or return between, so place_new_X can run the same statements on given memory.
//   - An owner O is made with &O{} (its block field starts empty) and never copied: every value
//     of type O in the package is the operand of &, a selection, or a field of such an object.
//
// What is not the same: a block stays reachable while one of its objects is. The list leaves out
// classes that own large structures for that reason. The compiler runs in one thread, as the
// node store requires already (rt_ids.go), so next() takes no lock.
//
// usage: slabs [-n] <dir of package closure>
package main

import (
	_ "embed"
	"fmt"
	"go/ast"
	"go/token"
	"go/types"
	"os"
	"path/filepath"
	"sort"
	"strings"

	"postflip/rw"
)

//go:embed classes.txt
var classes string

func fail(format string, a ...any) {
	fmt.Fprintf(os.Stderr, "slabs: "+format+": nothing written\n", a...)
	os.Exit(1)
}

func main() {
	if f := os.Getenv("SLABS_CLASSES"); f != "" { // the test's list
		b, err := os.ReadFile(f)
		if err != nil {
			fail("%v", err)
		}
		classes = string(b)
	}
	rw.Load(os.Args[len(os.Args)-1])
	owner := map[string]string{}
	for _, l := range strings.Split(classes, "\n") {
		l, _, _ = strings.Cut(l, "#")
		switch f := strings.Fields(l); {
		case len(f) == 1:
			owner[f[0]] = ""
		case len(f) == 3 && f[1] == "in":
			owner[f[0]] = f[2]
		case len(f) != 0:
			fail("classes.txt: %q", l)
		}
	}
	scope := rw.Pkg.Scope()
	if scope.Lookup("slab_") == nil {
		fail("the runtime has no slab_")
	}
	types_ := map[string]*ast.TypeSpec{}
	news := map[string][]*ast.FuncDecl{} // by class
	gen := func(n ast.Node) bool {
		return strings.HasPrefix(filepath.Base(rw.Fset.Position(n.Pos()).Filename), "g_")
	}
	declOf := map[*ast.TypeSpec]*ast.GenDecl{}
	for _, f := range rw.Files {
		if !gen(f) {
			continue
		}
		for _, d := range f.Decls {
			switch d := d.(type) {
			case *ast.GenDecl:
				for _, s := range d.Specs {
					if t, ok := s.(*ast.TypeSpec); ok {
						types_[t.Name.Name] = t
						declOf[t] = d
					}
				}
			case *ast.FuncDecl:
				if x := made(d); x != "" {
					news[x] = append(news[x], d)
				}
			}
		}
	}
	names := []string{}
	for x := range owner {
		names = append(names, x)
	}
	sort.Strings(names)
	nnew, ncall := 0, 0
	fields := map[*ast.TypeSpec][]string{}
	for _, x := range names {
		x, o := x, owner[x]
		if scope.Lookup(x+"_slab_") != nil || o != "" && hasField(scope, o, "slab_"+strings.TrimPrefix(x, o+"_")+"_") {
			continue // an earlier run's
		}
		ts := types_[x]
		if ts == nil || len(news[x]) == 0 {
			fail("no class %s made by a new_ function of the known shape", x)
		}
		if ts.TypeParams != nil && o == "" {
			fail("%s: a generic class needs an owner", x)
		}
		if o == "" {
			after(declOf[ts], fmt.Sprintf("\n\nvar %s_slab_ gslab_[%s]", x, x))
			for _, fd := range news[x] {
				nnew++
				lit := fd.Body.List[0].(*ast.AssignStmt).Rhs[0]
				rw.Rewrite[lit] = func() string { return x + "_slab_.next()" }
			}
			continue
		}
		os_ := types_[o]
		if os_ == nil {
			fail("no class %s", o)
		}
		if why := copied(o); why != "" {
			fail("%s: an object is copied (%s)", o, why)
		}
		// the calls in the owner's methods
		found := false
		for _, fd := range news[x] {
			used := false
			for _, id := range rw.UsesOf[rw.Info.Defs[fd.Name]] {
				var call *ast.CallExpr
				for p := rw.Parent[id]; call == nil && p != nil; p = rw.Parent[p] {
					switch q := p.(type) {
					case *ast.CallExpr:
						call = q
					case *ast.IndexExpr, *ast.IndexListExpr:
					default:
						p = nil
					}
					if p == nil {
						break
					}
				}
				m := method(id)
				if call == nil || m == nil || recv(m) != o {
					continue
				}
				used, found = true, true
				ncall++
				call_, field := call, "slab_"+strings.TrimPrefix(x, o+"_")+"_"
				rw.Rewrite[call] = func() string {
					a := []string{"this." + field + ".next()"}
					for _, e := range call_.Args {
						a = append(a, rw.Render(e))
					}
					return "place_" + rw.Render(call_.Fun) + "(" + strings.Join(a, ", ") + ")"
				}
			}
			if used {
				nnew++
				fd := fd
				if scope.Lookup("place_"+fd.Name.Name) == nil {
					rw.Rewrite[fd] = func() string { return rw.RenderChildren(fd) + "\n\n" + place(fd) }
				}
			}
		}
		if !found {
			fail("%s is not made in a method of %s", x, o)
		}
		// X[N, E]: the owner's own parameters
		ps := []string{}
		if ts.TypeParams != nil {
			for _, f := range os_.TypeParams.List {
				for _, n := range f.Names {
					ps = append(ps, n.Name)
				}
			}
		}
		class := x
		if len(ps) > 0 {
			class += "[" + strings.Join(ps, ", ") + "]"
		}
		fields[os_] = append(fields[os_], fmt.Sprintf("slab_%s_ slab_[%s]", strings.TrimPrefix(x, o+"_"), class))
	}
	for ts, fs := range fields {
		st := ts.Type.(*ast.StructType)
		rw.Rewrite[st] = func() string {
			s := rw.RenderChildren(st)
			return strings.TrimSuffix(s, "}") + "\t" + strings.Join(fs, "\n\t") + "\n}"
		}
	}
	fmt.Fprintf(os.Stderr, "slabs: %d classes, %d constructors, %d calls in owners\n", len(names), nnew, ncall)
	if os.Args[1] == "-n" {
		return
	}
	fmt.Fprintf(os.Stderr, "slabs: files changed: %d\n", rw.SaveChecked())
}

func hasField(scope *types.Scope, class, field string) bool {
	if tn, ok := scope.Lookup(class).(*types.TypeName); ok {
		if st, ok := tn.Type().Underlying().(*types.Struct); ok {
			for i := 0; i < st.NumFields(); i++ {
				if st.Field(i).Name() == field {
					return true
				}
			}
		}
	}
	return false
}

// after registers text after a declaration.
func after(d *ast.GenDecl, text string) {
	rw.Rewrite[d] = func() string { return rw.RenderChildren(d) + text }
}

// made is the class of `this := &X{}` when fd is a new_ function of the known shape.
func made(fd *ast.FuncDecl) string {
	if fd.Recv != nil || fd.Body == nil || !strings.HasPrefix(fd.Name.Name, "new_") || len(fd.Body.List) < 2 {
		return ""
	}
	l := fd.Body.List
	as, ok := l[0].(*ast.AssignStmt)
	if !ok || as.Tok != token.DEFINE || len(as.Rhs) != 1 || rw.Text(as.Lhs[0]) != "this" {
		return ""
	}
	u, ok := as.Rhs[0].(*ast.UnaryExpr)
	if !ok || u.Op != token.AND {
		return ""
	}
	cl, ok := u.X.(*ast.CompositeLit)
	if !ok || len(cl.Elts) != 0 {
		return ""
	}
	if r, ok := l[len(l)-1].(*ast.ReturnStmt); !ok || len(r.Results) != 1 || rw.Text(r.Results[0]) != "this" {
		return ""
	}
	good := true
	for _, s := range l[1 : len(l)-1] {
		ast.Inspect(s, func(n ast.Node) bool {
			switch n := n.(type) {
			case *ast.FuncLit, *ast.ReturnStmt, *ast.DeferStmt:
				good = false
			case *ast.AssignStmt:
				for _, h := range n.Lhs {
					good = good && rw.Text(h) != "this"
				}
			}
			return good
		})
	}
	if !good {
		return ""
	}
	t := cl.Type
	switch x := t.(type) {
	case *ast.IndexExpr:
		t = x.X
	case *ast.IndexListExpr:
		t = x.X
	}
	return rw.Text(t)
}

// place is new_X without the allocation: the statements between, on given memory.
func place(fd *ast.FuncDecl) string {
	t := fd.Body.List[0].(*ast.AssignStmt).Rhs[0].(*ast.UnaryExpr).X.(*ast.CompositeLit).Type
	var b strings.Builder
	b.WriteString("// place_" + fd.Name.Name + " is " + fd.Name.Name + " on memory that nothing has used; it returns it.\nfunc place_" + fd.Name.Name)
	if fd.Type.TypeParams != nil {
		tp := fd.Type.TypeParams
		b.WriteString("[")
		for i, f := range tp.List {
			if i > 0 {
				b.WriteString(", ")
			}
			b.WriteString(rw.Text(f))
		}
		b.WriteString("]")
	}
	b.WriteString("(this *" + rw.Text(t))
	for _, f := range fd.Type.Params.List {
		b.WriteString(", " + rw.Text(f))
	}
	b.WriteString(") *" + rw.Text(t) + " {\n")
	for _, s := range fd.Body.List[1:] {
		b.WriteString("\t" + rw.Render(s) + "\n")
	}
	b.WriteString("}")
	return b.String()
}

func method(n ast.Node) *ast.FuncDecl {
	for p := rw.Parent[n]; p != nil; p = rw.Parent[p] {
		if fd, ok := p.(*ast.FuncDecl); ok {
			if fd.Recv == nil {
				return nil
			}
			return fd
		}
	}
	return nil
}

func recv(fd *ast.FuncDecl) string {
	t := fd.Recv.List[0].Type
	if s, ok := t.(*ast.StarExpr); ok {
		t = s.X
	}
	switch x := t.(type) {
	case *ast.IndexExpr:
		t = x.X
	case *ast.IndexListExpr:
		t = x.X
	}
	return rw.Text(t)
}

// copied says where a struct value holding an O is copied ("" for nowhere).
func copied(o string) string {
	obj := rw.Pkg.Scope().Lookup(o)
	memo := map[types.Type]int{}
	var holds func(t types.Type) bool
	holds = func(t types.Type) bool {
		t = types.Unalias(t)
		if m := memo[t]; m != 0 {
			return m == 2
		}
		memo[t] = 1
		r := false
		if n, ok := t.(*types.Named); ok && n.Origin().Obj() == obj {
			r = true
		}
		switch u := t.Underlying().(type) {
		case *types.Struct:
			for i := 0; i < u.NumFields() && !r; i++ {
				r = holds(u.Field(i).Type())
			}
		case *types.Array:
			r = r || holds(u.Elem())
		}
		if r {
			memo[t] = 2
		}
		return r
	}
	why := ""
	for e, tv := range rw.Info.Types {
		if why != "" {
			break
		}
		if !tv.IsValue() || !holds(tv.Type) {
			continue
		}
		switch p := rw.Up(e).(type) {
		case *ast.SelectorExpr:
			continue
		case *ast.UnaryExpr:
			if p.Op == token.AND {
				continue
			}
		}
		why = rw.Fset.Position(e.Pos()).String()
	}
	return why
}
