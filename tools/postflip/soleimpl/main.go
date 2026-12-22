// Command soleimpl is a post-flip step: an interface that one class implements (with its
// subclasses) becomes that class. A value is then a pointer to the class: a call is a call, a
// cast is nothing, and a set of such values compares addresses.
//
// classes.txt lists `I = C`. The tool checks that C, and the classes that embed it, are the only
// types with a field self_ or a constructor that implement I, and then rewrites
//
//	I[A, B]                              ->  *C[A, B]
//	icast_I_..(x.self()), cast_[I](..),  ->  x
//	gcast_I_N_E[N, E](x.self())
//	to_C[A, B](v)   with v an I          ->  v         (cast_[*C[A, B]](v) as well)
//	tc_I.., tch_I..                      ->  tc_p_C..[A, B]()   (compared by address)
//	elemsBy_(v.m(), <cast to J>)         ->  elemsT_(v.m_rListOf_J())
//	v == x.self()                        ->  v == x
//
// C must have no equals or hashCode; its instances of known type are registered (regGoEquals_), so
// that generic code compares them by address too.
//
// A *C is not the object when that is of a subclass, so a value that goes to another interface is
// converted from v.self(). These places are found by type; one that is not understood stops the step.
//
// usage: soleimpl [-n] <dir of package closure>
package main

import (
	_ "embed"
	"fmt"
	"go/ast"
	"go/token"
	"go/types"
	"os"
	"sort"
	"strings"

	"postflip/rw"
)

//go:embed classes.txt
var list string

type sole struct {
	i, c string       // the names
	obj  types.Object // I
	cls  *types.Named // C
}

var (
	soles []*sole
	stop  []string
	count = map[string]int{}
	insts = map[string]bool{} // the classes with their arguments known, for regGoEquals_
)

// open reports that a type argument of t is a type parameter.
func open(t types.Type) bool {
	n := named(t)
	for k := 0; n != nil && k < n.TypeArgs().Len(); k++ {
		a := types.Unalias(n.TypeArgs().At(k))
		if p, ok := a.(*types.Pointer); ok {
			a = types.Unalias(p.Elem())
		}
		if _, ok := a.(*types.TypeParam); ok || open(a) {
			return true
		}
	}
	return false
}

// register adds insts to the call of regGoEquals_.
func register() {
	for _, f := range rw.Files {
		ast.Inspect(f, func(x ast.Node) bool {
			c, ok := x.(*ast.CallExpr)
			if !ok || rw.Text(c.Fun) != "regGoEquals_" || !strings.HasSuffix(rw.Fset.Position(c.Pos()).Filename, "g_0casts.go") {
				return true
			}
			var names []string
			for n := range insts {
				names = append(names, n)
			}
			sort.Strings(names)
			first := c.Args[0]
			rw.Rewrite[first] = func() string {
				s := ""
				for _, n := range names {
					s += "(" + n + ")(nil),\n\t\t"
				}
				return s + rw.RenderChildren(first)
			}
			return false
		})
	}
}

func fail(n ast.Node, why string) {
	stop = append(stop, fmt.Sprintf("%s: %s: %s", rw.Fset.Position(n.Pos()), why, rw.Text(n)))
}

func named(t types.Type) *types.Named {
	n, _ := types.Unalias(t).(*types.Named)
	return n
}

// ofI is the entry whose interface t is.
func ofI(t types.Type) *sole {
	if n := named(t); n != nil {
		for _, s := range soles {
			if n.Obj() == s.obj {
				return s
			}
		}
	}
	return nil
}

// ofC is the entry whose class t points to.
func ofC(t types.Type) *sole {
	if p, ok := types.Unalias(t).(*types.Pointer); ok {
		if n := named(p.Elem()); n != nil {
			for _, s := range soles {
				if n.Obj() == s.cls.Obj() {
					return s
				}
			}
		}
	}
	return nil
}

func typ(e ast.Expr) types.Type { return rw.Info.TypeOf(e) }

func args(t types.Type) string {
	n := named(t)
	if n == nil || n.TypeArgs().Len() == 0 {
		return ""
	}
	var a []string
	for k := 0; k < n.TypeArgs().Len(); k++ {
		t := n.TypeArgs().At(k)
		if s := ofI(t); s != nil { // an I within the arguments
			a = append(a, "*"+s.c+args(t))
			continue
		}
		a = append(a, types.TypeString(t, func(*types.Package) string { return "" }))
	}
	return "[" + strings.Join(a, ", ") + "]"
}

// castTo is the entry of the interface that function fun casts to, and I with its arguments.
func castTo(fun ast.Expr) (*sole, types.Type) {
	name := ""
	switch f := rw.Unparen(fun).(type) {
	case *ast.Ident:
		name = f.Name
	case *ast.IndexExpr:
		if id, ok := f.X.(*ast.Ident); ok {
			name = id.Name
		}
	case *ast.IndexListExpr:
		if id, ok := f.X.(*ast.Ident); ok {
			name = id.Name
		}
	}
	if name != "cast_" && !strings.HasPrefix(name, "icast_") && !strings.HasPrefix(name, "gcast_") {
		return nil, nil
	}
	sg, ok := typ(fun).(*types.Signature)
	if !ok || sg.Results().Len() != 1 {
		return nil, nil
	}
	t := sg.Results().At(0).Type()
	return ofI(t), t
}

// selfOf is x when e is x.self() with x a *C.
func selfOf(e ast.Expr) ast.Expr {
	if c, ok := rw.Unparen(e).(*ast.CallExpr); ok && len(c.Args) == 0 {
		if s, ok := c.Fun.(*ast.SelectorExpr); ok && s.Sel.Name == "self" && ofC(typ(s.X)) != nil {
			return s.X
		}
	}
	return nil
}

// conv is e, an I, as a value of interface type to.
func conv(e ast.Expr, to types.Type) func() string {
	txt := func() string {
		s := rw.Render(e)
		if _, ok := rw.Unparen(e).(*ast.UnaryExpr); ok {
			s = "(" + s + ")"
		}
		return s + ".self()"
	}
	if it, ok := to.Underlying().(*types.Interface); ok && it.Empty() {
		return txt
	}
	q := types.TypeString(to, func(*types.Package) string { return "" })
	return func() string { return "cast_[" + q + "](" + txt() + ")" }
}

func isIface(t types.Type) bool {
	if t == nil {
		return false
	}
	if _, ok := types.Unalias(t).(*types.TypeParam); ok {
		return false
	}
	return types.IsInterface(t)
}

// target is the type that e is assigned to where it stands, nil when it is not assigned.
func target(e ast.Expr) types.Type {
	switch p := rw.Up(e).(type) {
	case *ast.CallExpr:
		if tv := rw.Info.Types[p.Fun]; tv.IsType() {
			return tv.Type
		}
		sg, ok := typ(p.Fun).Underlying().(*types.Signature)
		if !ok {
			return nil // a builtin
		}
		for k, a := range p.Args {
			if rw.Unparen(a) != rw.Unparen(e) {
				continue
			}
			n := sg.Params().Len()
			if sg.Variadic() && k >= n-1 {
				return sg.Params().At(n - 1).Type().(*types.Slice).Elem()
			}
			return sg.Params().At(k).Type()
		}
	case *ast.AssignStmt:
		if p.Tok == token.DEFINE || len(p.Lhs) != len(p.Rhs) {
			return nil
		}
		for k := range p.Rhs {
			if rw.Unparen(p.Rhs[k]) == rw.Unparen(e) {
				return typ(p.Lhs[k])
			}
		}
	case *ast.ValueSpec:
		if p.Type != nil {
			return typ(p.Type)
		}
	case *ast.ReturnStmt:
		for u := rw.Parent[ast.Node(p)]; u != nil; u = rw.Parent[u] {
			var sg *types.Signature
			switch f := u.(type) {
			case *ast.FuncLit:
				sg = typ(f).(*types.Signature)
			case *ast.FuncDecl:
				sg = rw.Info.Defs[f.Name].Type().(*types.Signature)
			default:
				continue
			}
			for k := range p.Results {
				if rw.Unparen(p.Results[k]) == rw.Unparen(e) && k < sg.Results().Len() {
					return sg.Results().At(k).Type()
				}
			}
			return nil
		}
	case *ast.KeyValueExpr:
		if p.Value == e {
			if id, ok := p.Key.(*ast.Ident); ok {
				if v, ok := rw.Info.Uses[id].(*types.Var); ok && v.IsField() {
					return v.Type()
				}
			}
			fail(p, "a value in a literal")
		}
	case *ast.CompositeLit, *ast.SendStmt, *ast.IndexExpr, *ast.TypeAssertExpr, *ast.TypeSwitchStmt:
		fail(p, "a use that is not known")
	}
	return nil
}

func main() {
	if f := os.Getenv("SOLEIMPL_CLASSES"); f != "" { // the test
		b, err := os.ReadFile(f)
		if err != nil {
			panic(err)
		}
		list = string(b)
	}
	rw.Load(os.Args[len(os.Args)-1])
	sc := rw.Pkg.Scope()
	for _, l := range strings.Split(list, "\n") {
		if l = strings.TrimSpace(l); l == "" || l[0] == '#' {
			continue
		}
		i, c, _ := strings.Cut(l, " = ")
		if sc.Lookup(i) == nil {
			continue // done
		}
		soles = append(soles, &sole{i, c, sc.Lookup(i), sc.Lookup(c).Type().(*types.Named)})
	}
	for _, s := range soles {
		check(s)
	}
	for _, f := range rw.Files {
		for _, d := range f.Decls {
			if gone(d) {
				d := d
				rw.Rewrite[d] = func() string { return rw.DelDoc }
				continue
			}
			ast.Inspect(d, visit)
		}
	}
	register()
	for _, s := range stop {
		fmt.Fprintln(os.Stderr, "soleimpl: stopped:", s)
	}
	fmt.Fprintln(os.Stderr, "soleimpl:", count)
	if len(stop) > 0 {
		os.Exit(1)
	}
	if len(soles) > 0 && os.Args[1] != "-n" {
		fmt.Fprintf(os.Stderr, "soleimpl: files changed: %d\n", rw.SaveChecked())
	}
}

// check stops the step when a class other than C and its subclasses implements I (by the names
// of its methods: C and I are generic).
func check(s *sole) {
	it := s.obj.Type().Underlying().(*types.Interface)
	for _, m := range []string{"equals", "hashCode"} {
		if rw.HasMethod(types.NewPointer(s.cls), m) {
			stop = append(stop, s.c+" has "+m)
		}
	}
	for _, n := range rw.Pkg.Scope().Names() {
		o, ok := rw.Pkg.Scope().Lookup(n).(*types.TypeName)
		if !ok || o.IsAlias() || types.IsInterface(o.Type()) {
			continue
		}
		all := true
		for k := 0; k < it.NumMethods() && all; k++ {
			all = rw.HasMethod(types.NewPointer(o.Type()), it.Method(k).Name())
		}
		if !all || embeds(o.Type(), s.cls, 0) {
			continue
		}
		stop = append(stop, n+" implements "+s.i+" too")
	}
}

func embeds(t types.Type, c *types.Named, d int) bool {
	n := named(t)
	if n == nil || d > 8 {
		return false
	}
	if n.Obj() == c.Obj() {
		return true
	}
	st, ok := n.Underlying().(*types.Struct)
	for k := 0; ok && k < st.NumFields(); k++ {
		if st.Field(k).Embedded() && embeds(st.Field(k).Type(), c, d+1) {
			return true
		}
	}
	return false
}

// gone reports the declarations that only served I: itself, its casts and its descriptors.
func gone(d ast.Decl) bool {
	var id *ast.Ident
	switch d := d.(type) {
	case *ast.FuncDecl:
		if d.Recv == nil {
			id = d.Name
		}
	case *ast.GenDecl:
		if len(d.Specs) == 1 {
			switch sp := d.Specs[0].(type) {
			case *ast.TypeSpec:
				id = sp.Name
			case *ast.ValueSpec:
				id = sp.Names[0]
			}
		}
	}
	if id == nil {
		return false
	}
	for _, s := range soles {
		if id.Name == s.i {
			return true
		}
		for _, p := range []string{"icast_", "gcast_", "tc_", "tch_"} {
			if strings.HasPrefix(id.Name, p+s.i+"_") {
				return true
			}
		}
	}
	return false
}

func visit(x ast.Node) bool {
	e, ok := x.(ast.Expr)
	if !ok {
		return true
	}
	if _, done := rw.Rewrite[x]; done {
		return true
	}
	tv := rw.Info.Types[e]
	// The type itself.
	if tv.IsType() {
		if s := ofI(tv.Type); s != nil {
			switch p := rw.Parent[e].(type) {
			case *ast.IndexListExpr:
				if p.X == e {
					return true // the name in I[A, B]
				}
			case *ast.IndexExpr:
				if p.X == e {
					return true
				}
			}
			switch e.(type) {
			case *ast.Ident, *ast.IndexListExpr, *ast.IndexExpr:
				count["types"]++
				if a := args(tv.Type); !open(tv.Type) {
					insts["*"+s.c+a] = true
				}
				rw.Rewrite[e] = func() string { return "*" + s.c + strings.TrimPrefix(rw.RenderChildren(e), s.i) }
			}
		}
		return true
	}
	switch e := e.(type) {
	case *ast.CallExpr:
		call(e)
	case *ast.BinaryExpr:
		if e.Op == token.EQL || e.Op == token.NEQ {
			compare(e, e.X, e.Y)
			compare(e, e.Y, e.X)
		}
	case *ast.Ident, *ast.IndexExpr, *ast.IndexListExpr:
		value(e)
	}
	// An I that goes to another interface.
	if s := ofI(tv.Type); s != nil && tv.IsValue() {
		if to := target(e); to != nil && isIface(to) && ofI(to) == nil {
			outward(e, to)
		}
	}
	return true
}

func outward(e ast.Expr, to types.Type) {
	p, isCall := rw.Up(e).(*ast.CallExpr)
	if isCall && rw.Info.Types[p.Fun].IsType() {
		if g, ok := rw.Up(p).(*ast.CallExpr); ok && rw.Text(g.Fun) == "Annotatable_getAnnotation" {
			count["annotation"]++
			rw.Rewrite[g] = func() string { return rw.Render(e) + ".getAnnotationUntyped()" }
			return
		}
		count["converted"]++
		c := conv(e, to)
		rw.Rewrite[p] = c
		return
	}
	if isCall {
		if s, ok := castFrom(p); ok && s != nil {
			return // to_C(v), see call
		}
		if s, _ := castTo(p.Fun); s != nil {
			return
		}
	}
	count["converted"]++
	// The rewrite of e itself may exist already (a cast that goes): wrap it.
	old, had := rw.Rewrite[e]
	inner := func() string {
		if had {
			return old()
		}
		return rw.RenderChildren(e)
	}
	if it, ok := to.Underlying().(*types.Interface); ok && it.Empty() {
		rw.Rewrite[e] = func() string { return inner() + ".self()" }
		return
	}
	q := types.TypeString(to, func(*types.Package) string { return "" })
	rw.Rewrite[e] = func() string { return "cast_[" + q + "](" + inner() + ".self())" }
}

// castFrom reports that c is to_C(v) or cast_[*C](v).
func castFrom(c *ast.CallExpr) (*sole, bool) {
	if len(c.Args) != 1 {
		return nil, false
	}
	name, _, _ := strings.Cut(rw.Text(c.Fun), "[")
	for _, s := range soles {
		if name == "to_"+s.c || name == "cast_" && ofC(typ(c)) == s {
			return s, true
		}
	}
	return nil, false
}

func call(c *ast.CallExpr) {
	if s, t := castTo(c.Fun); s != nil && len(c.Args) == 1 {
		a := c.Args[0]
		if x := selfOf(a); x != nil {
			count["casts"]++
			rw.Rewrite[c] = func() string { return rw.Render(x) }
		} else if ofI(typ(a)) != nil {
			count["casts"]++
			rw.Rewrite[c] = func() string { return rw.Render(a) }
		} else {
			count["class casts"]++
			rw.Rewrite[c] = func() string { return "to_" + s.c + args(t) + "(" + rw.Render(a) + ")" }
		}
		return
	}
	if s, ok := castFrom(c); ok && s != nil && ofI(typ(c.Args[0])) == s {
		count["casts"]++
		rw.Rewrite[c] = func() string { return rw.Render(c.Args[0]) }
		return
	}
	// A list of the class's own elements, read through the untyped view.
	if name, _ := rw.CallName(c); strings.HasPrefix(name, "elemsBy_") && len(c.Args) == 2 {
		s, _ := castTo(c.Args[1])
		m, ok := c.Args[0].(*ast.CallExpr)
		if s == nil || !ok || len(m.Args) != 0 {
			return
		}
		sel, ok := m.Fun.(*ast.SelectorExpr)
		if !ok || ofI(typ(sel.X)) == nil && ofC(typ(sel.X)) == nil {
			return
		}
		short := s.c[strings.LastIndex(s.c, "_")+1:]
		typed := sel.Sel.Name + "_rListOf_" + short
		var cls *sole
		if cls = ofI(typ(sel.X)); cls == nil {
			cls = ofC(typ(sel.X))
		}
		if !rw.HasMethod(types.NewPointer(cls.cls), typed) {
			return
		}
		count["typed loops"]++
		rw.Rewrite[c] = func() string { return "elemsT_(" + rw.Render(sel.X) + "." + typed + "())" }
	}
}

func compare(b *ast.BinaryExpr, v, o ast.Expr) {
	if ofI(typ(v)) == nil || ofI(typ(o)) != nil {
		return
	}
	if rw.Info.Types[o].IsNil() {
		return
	}
	x := selfOf(o)
	if x == nil {
		fail(b, "a comparison with something else")
		return
	}
	count["compared"]++
	rw.Rewrite[rw.Unparen(o)] = func() string { return rw.Render(x) }
}

// value rewrites the casts and descriptors that are used as values.
func value(e ast.Expr) {
	if p, ok := rw.Parent[e].(*ast.CallExpr); ok && p.Fun == e {
		if s, _ := castTo(e); s != nil {
			return // a call, see call
		}
	}
	if s, t := castTo(e); s != nil {
		if p, ok := rw.Parent[e].(ast.Expr); ok {
			if q, _ := castTo(p); q != nil {
				return // the name in F[A, B]
			}
		}
		count["cast values"]++
		rw.Rewrite[e] = func() string { return "to_" + s.c + args(t) }
		return
	}
	id, ok := e.(*ast.Ident)
	if !ok || !strings.HasPrefix(id.Name, "tc_") && !strings.HasPrefix(id.Name, "tch_") {
		return
	}
	for _, s := range soles {
		if !strings.HasPrefix(id.Name, "tc_"+s.i+"_") && !strings.HasPrefix(id.Name, "tch_"+s.i+"_") {
			continue
		}
		count["descriptors"]++
		if v, ok := rw.Info.Uses[id].(*types.Var); ok { // a *tconv_[I[A, B]]
			t := v.Type().(*types.Pointer).Elem().(*types.Named).TypeArgs().At(0)
			rw.Rewrite[id] = func() string { return "tc_p_" + s.c + "_N__E_" + args(t) + "()" }
		} else { // a generic function: the arguments follow
			rw.Rewrite[id] = func() string { return "tc_p_" + s.c + "_N__E_" }
		}
	}
}
