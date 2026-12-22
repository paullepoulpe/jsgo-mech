// Command selfclass is a post-flip step: an object says which class it is of with a byte, not with
// a pointer to itself. A class with subclasses has a field self_, an interface holding the most
// derived object, on which its methods dispatch: 16 bytes in each object, two pointers for the
// collector to follow, and all it tells is the class.
//
//	type Base struct {                      type Base struct {
//		self_ Base_I                 ->        a      int32
//		a     int32                            class_ uint8 // see real_
//		b     int32                            b      int32
//	}                                       }
//	this.self_ = this                 ->    this.class_ = Base_class_Sub
//	if p, _ := this.self_.(*Sub); p == this {   ->   if this.class_ == Base_class_Sub {
//	this.self_.m_impl()               ->    this.real_().m_impl()
//
// where real_ gives what self_ held, by the class (nil if none was set): the method table of the
// class, looked up by its number, and the object's address. (A switch over the classes of JSType
// took 4.6% of the time of CHECKS.) It relies on that the
// superclass is the first field of a class, so that an object and its part of the class Base have
// one address.
//
// Proof obligations, checked here for each class named: self_ is assigned only as `x.self_ = x`,
// with x a pointer to a class that has Base at offset 0, by embedding alone; it is not set in a
// composite literal and its address is not taken; the class has no type parameters. A class that
// does not meet them ends the run.
//
// usage: selfclass Base... <dir of package closure>
package main

import (
	"fmt"
	"go/ast"
	"go/token"
	"go/types"
	"os"
	"sort"
	"strings"

	"postflip/rw"
)

func main() {
	args := os.Args[1:]
	rw.WithTests = true
	rw.Load(args[len(args)-1])
	for _, name := range args[:len(args)-1] {
		class(name)
	}
	fmt.Fprintf(os.Stderr, "selfclass: files changed: %d\n", rw.SaveChecked())
}

func fail(n ast.Node, format string, a ...any) {
	fmt.Fprintf(os.Stderr, "selfclass: %s: %s\n", rw.Fset.Position(n.Pos()), fmt.Sprintf(format, a...))
	os.Exit(1)
}

func class(base string) {
	sizes := types.SizesFor("gc", "amd64")
	obj := rw.Pkg.Scope().Lookup(base)
	if obj == nil {
		fmt.Fprintf(os.Stderr, "selfclass: no class %s\n", base)
		os.Exit(1)
	}
	var ts *ast.TypeSpec
	var decl *ast.GenDecl
	for id, o := range rw.Info.Defs {
		if o == obj {
			ts = rw.Parent[id].(*ast.TypeSpec)
			decl = rw.Parent[ts].(*ast.GenDecl)
		}
	}
	if ts.TypeParams != nil {
		fail(ts, "%s has type parameters", base)
	}
	st, ok := ts.Type.(*ast.StructType)
	if !ok || len(st.Fields.List) < 2 {
		fail(ts, "%s is no struct with fields beside self_", base)
	}
	var self types.Object
	first := st.Fields.List[0]
	if len(first.Names) == 1 && first.Names[0].Name == "self_" {
		self = rw.Info.Defs[first.Names[0]]
	} else if hasField(st, "class_") {
		fmt.Fprintf(os.Stderr, "selfclass: %s: done before\n", base)
		return
	} else {
		fail(ts, "self_ is not the first field of %s", base)
	}
	iface := rw.Text(first.Type)

	classes := map[string]bool{}
	asserts, calls := 0, 0
	constOf := func(c string) string { return base + "_class_" + c }
	for _, id := range rw.UsesOf[self] {
		sel, ok := rw.Parent[id].(*ast.SelectorExpr)
		if !ok {
			fail(id, "self_ in a literal")
		}
		x := sel.X
		switch p := rw.Parent[sel].(type) {
		case *ast.UnaryExpr:
			if p.Op == token.AND {
				fail(id, "the address of self_ is taken")
			}
		case *ast.AssignStmt:
			if len(p.Lhs) != 1 || p.Lhs[0] != ast.Expr(sel) {
				break // read
			}
			c := subclass(rw.Info.TypeOf(p.Rhs[0]), obj)
			if p.Tok != token.ASSIGN || rw.Text(p.Rhs[0]) != rw.Text(x) || c == "" {
				fail(p, "self_ is given something else than the object")
			}
			classes[c] = true
			rw.Rewrite[p] = func() string { return rw.Render(x) + ".class_ = " + constOf(c) }
			continue
		case *ast.TypeAssertExpr:
			if s, c := exact(p, x, obj); s != nil {
				classes[c] = true
				asserts++
				ifs := s
				rw.Rewrite[ifs] = func() string {
					text := "if " + rw.Render(x) + ".class_ == " + constOf(c) + " " + rw.Render(ifs.Body)
					if ifs.Else != nil {
						text += " else " + rw.Render(ifs.Else)
					}
					return text
				}
				continue
			}
		}
		calls++
		rw.Rewrite[sel] = func() string { return rw.Render(x) + ".real_()" }
	}
	var names []string
	for c := range classes {
		names = append(names, c)
	}
	sort.Strings(names)
	if len(names) > 255 {
		fail(ts, "too many classes")
	}

	// the byte goes before the last field: a comment behind that one stays with it
	last := st.Fields.List[len(st.Fields.List)-1]
	rw.Rewrite[first] = func() string { return rw.Del }
	rw.Rewrite[last] = func() string {
		return "class_ uint8 // the most derived class: see real_ (post-flip)\n\t" + rw.RenderChildren(last)
	}
	rw.Rewrite[decl] = func() string {
		var b strings.Builder
		b.WriteString(rw.RenderChildren(decl))
		fmt.Fprintf(&b, "\n\n// The classes of %s, as class_ tells them (post-flip).\nconst (\n", base)
		for i, c := range names {
			if i == 0 {
				fmt.Fprintf(&b, "\t%s uint8 = iota + 1\n", constOf(c))
			} else {
				fmt.Fprintf(&b, "\t%s\n", constOf(c))
			}
		}
		fmt.Fprintf(&b, ")\n\n// %s_nils_ holds a nil of each class, for its method table (post-flip).\n", base)
		fmt.Fprintf(&b, "var %s_nils_ = [...]%s{\n", base, iface)
		for _, c := range names {
			fmt.Fprintf(&b, "\t%s: (*%s)(nil),\n", constOf(c), c)
		}
		fmt.Fprintf(&b, "}\n\n// real_ is the object as one of its most derived class, which starts with its %s: an interface is\n// the method table of the class and the address (post-flip). No switch: it is called on each dispatch.\n", base)
		fmt.Fprintf(&b, "func (this *%s) real_() %s {\n\tif this.class_ == 0 {\n\t\treturn nil\n\t}\n", base, iface)
		fmt.Fprintf(&b, "\tr := %s_nils_[this.class_]\n\t(*[2]unsafe.Pointer)(unsafe.Pointer(&r))[1] = unsafe.Pointer(this)\n\treturn r\n}", base)
		return b.String()
	}
	needUnsafe(ts)
	var vars []*types.Var
	t := obj.Type().Underlying().(*types.Struct)
	for i := 1; i < t.NumFields(); i++ {
		if i == t.NumFields()-1 {
			vars = append(vars, types.NewField(0, rw.Pkg, "class_", types.Typ[types.Uint8], false))
		}
		vars = append(vars, t.Field(i))
	}
	fmt.Fprintf(os.Stderr, "selfclass: %s: %d to %d bytes; %d classes, %d tests of the class, %d other uses\n",
		base, sizes.Sizeof(t), sizes.Sizeof(types.NewStruct(vars, nil)), len(names), asserts, calls)
}

func hasField(st *ast.StructType, name string) bool {
	for _, f := range st.Fields.List {
		if len(f.Names) == 1 && f.Names[0].Name == name {
			return true
		}
	}
	return false
}

// subclass is the name of the class that t points to, if base is its first part, or "".
func subclass(t types.Type, base types.Object) string {
	p, ok := types.Unalias(t).(*types.Pointer)
	if !ok {
		return ""
	}
	n, ok := types.Unalias(p.Elem()).(*types.Named)
	if !ok || n.TypeArgs() != nil {
		return ""
	}
	name := n.Obj().Name()
	for n.Obj() != base {
		s, ok := n.Underlying().(*types.Struct)
		if !ok || s.NumFields() == 0 || !s.Field(0).Embedded() {
			return ""
		}
		if n, ok = types.Unalias(s.Field(0).Type()).(*types.Named); !ok {
			return ""
		}
	}
	return name
}

// exact finds `if p, _ := x.self_.(*C); p == x {`, p being used only there, around the assertion a.
func exact(a *ast.TypeAssertExpr, x ast.Expr, base types.Object) (*ast.IfStmt, string) {
	as, ok := rw.Parent[a].(*ast.AssignStmt)
	if !ok || len(as.Lhs) != 2 || a.Type == nil {
		return nil, ""
	}
	s, ok := rw.Parent[as].(*ast.IfStmt)
	if !ok || s.Init != ast.Stmt(as) {
		return nil, ""
	}
	p, ok := as.Lhs[0].(*ast.Ident)
	blank, ok2 := as.Lhs[1].(*ast.Ident)
	cond, ok3 := s.Cond.(*ast.BinaryExpr)
	if !ok || !ok2 || !ok3 || blank.Name != "_" || cond.Op != token.EQL ||
		rw.Text(cond.X) != p.Name || rw.Text(cond.Y) != rw.Text(x) || len(rw.UsesOf[rw.Info.Defs[p]]) != 1 {
		return nil, ""
	}
	c := subclass(rw.Info.TypeOf(a.Type), base)
	if _, plain := x.(*ast.Ident); !plain || c == "" {
		return nil, ""
	}
	return s, c
}

// needUnsafe adds the import of unsafe to the file of n.
func needUnsafe(n ast.Node) {
	for _, f := range rw.Files {
		if f.Pos() > n.Pos() || n.Pos() > f.End() {
			continue
		}
		for _, i := range f.Imports {
			if i.Path.Value == `"unsafe"` {
				return
			}
		}
		if _, done := rw.Rewrite[f.Name]; !done {
			rw.Rewrite[f.Name] = func() string { return f.Name.Name + "\n\nimport \"unsafe\"" }
		}
	}
}
