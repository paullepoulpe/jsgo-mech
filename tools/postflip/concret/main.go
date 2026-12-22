// Command concret is a post-flip step: a variable, field, parameter or result declared as a typed
// view (ListT[T], SetT[T], MapT[K, V]) that only ever holds typed collections of one kind gets
// their type (*TList[T], *TSet[T], *TMap[K, V]).
//
// A view is an interface. A loop over one asks for its dynamic type first, and every call on it
// is dynamic; both can be read off the declaration when the type says which collection it is.
//
// Slots are the results of functions, the parameters of functions, fields and variables declared
// with a view type. Two slots are in one class when a value flows from one to the other. A class is
// converted when everything else that flows into it is null or x.asListT() (asSetT, asMapT) of a
// typed collection x. Not converted are the slots of a method whose name an interface has or whose
// value is taken, the parameters and results of function literals, and variables declared in any
// other way than by var or a plain :=.
//
//	func f() ListT[T] { return x.asListT() }     func f() *TList[T] { return x }
//	range elemsT_(s), it := jeachOf_(s)          range s.All(), it := s.each()
//	s.get_t(i), s.add_t(v), ...                  s.get(i), s.add(v), ...
//	s == nil, s = nil                            the same
//	any other use of s                           s.asListT()
//
// The last line is what makes the step safe: a use the tool does not know gets the view, which is
// the same object as before (x.asListT() is x under another type, and null for null).
//
// usage: concret [-n] <dir of package closure>
package main

import (
	"fmt"
	"go/ast"
	"go/token"
	"go/types"
	"os"
	"strings"

	"postflip/rw"
)

type kind struct {
	conc, as string
	calls    map[string]string // methods of the view that the collection has under another name
}

var kinds = map[string]*kind{
	"ListT": {"TList", "asListT", map[string]string{"size": "size", "isEmpty": "isEmpty", "get_t": "get", "add_t": "add", "set_t": "set", "remove_t": "removeAt"}},
	"SetT":  {"TSet", "asSetT", map[string]string{"size": "Len", "isEmpty": "IsEmpty", "add_t": "Add"}},
	"MapT":  {"TMap", "asMapT", map[string]string{"size": "Len", "isEmpty": "IsEmpty", "put_t": "Put"}},
}

type slot struct {
	up   *slot
	bad  string
	obj  types.Object // of the root: any member
	decl int          // values seen flowing in
}

var (
	slots   = map[types.Object]*slot{}
	inIface = map[string]bool{} // the names of the methods of interfaces
	decls   = map[*types.Func]*ast.FuncDecl{}
	count   = map[string]int{}
)

func named(t types.Type) *types.Named {
	if t == nil {
		return nil
	}
	n, _ := types.Unalias(t).(*types.Named)
	return n
}

// view is the kind of view that t is.
func view(t types.Type) *kind {
	if n := named(t); n != nil && n.Obj().Pkg() == rw.Pkg {
		return kinds[n.Obj().Name()]
	}
	return nil
}

func typ(e ast.Expr) types.Type { return rw.Info.TypeOf(e) }

func (s *slot) root() *slot {
	for s.up != nil {
		s = s.up
	}
	return s
}

func union(a, b *slot) {
	a, b = a.root(), b.root()
	if a != b {
		b.up = a
		if a.bad == "" {
			a.bad = b.bad
		}
	}
}

func poison(s *slot, why string, n ast.Node) {
	if s = s.root(); s.bad == "" {
		s.bad = why
		if n != nil {
			s.bad += " " + rw.Fset.Position(n.Pos()).String()
		}
	}
}

func origin(o types.Object) types.Object {
	switch o := o.(type) {
	case *types.Var:
		return o.Origin()
	case *types.Func:
		return o.Origin()
	}
	return o
}

func generated(n ast.Node) bool {
	f := rw.Fset.Position(n.Pos()).Filename
	return strings.HasPrefix(f[strings.LastIndex(f, "/")+1:], "g_")
}

// callee is the function that c calls.
func callee(c *ast.CallExpr) *types.Func {
	f := rw.Unparen(c.Fun)
	switch x := f.(type) {
	case *ast.IndexExpr:
		f = x.X
	case *ast.IndexListExpr:
		f = x.X
	}
	var id *ast.Ident
	switch x := f.(type) {
	case *ast.Ident:
		id = x
	case *ast.SelectorExpr:
		id = x.Sel
	default:
		return nil
	}
	fn, _ := rw.Info.Uses[id].(*types.Func)
	if fn == nil {
		return nil
	}
	return fn.Origin()
}

// of is the slot that e reads: a variable, a field, or the result of a call.
func of(e ast.Expr) *slot {
	switch x := rw.Unparen(e).(type) {
	case *ast.Ident:
		if v, ok := rw.Info.Uses[x].(*types.Var); ok {
			return slots[v.Origin()]
		}
	case *ast.SelectorExpr:
		if v, ok := rw.Info.Uses[x.Sel].(*types.Var); ok {
			return slots[v.Origin()]
		}
	case *ast.CallExpr:
		if f := callee(x); f != nil {
			return slots[f]
		}
	}
	return nil
}

// concrete is x when e is x.asListT() of a typed list x.
func concrete(e ast.Expr, k *kind) ast.Expr {
	c, ok := rw.Unparen(e).(*ast.CallExpr)
	if !ok || len(c.Args) != 0 {
		return nil
	}
	s, ok := c.Fun.(*ast.SelectorExpr)
	if !ok || s.Sel.Name != k.as {
		return nil
	}
	t := typ(s.X)
	if p, ok := types.Unalias(t).(*types.Pointer); ok {
		t = p.Elem()
	}
	if n := named(t); n == nil || n.Obj().Name() != k.conc {
		return nil
	}
	return s.X
}

func concreteText(x ast.Expr) string {
	if _, ok := types.Unalias(typ(x)).(*types.Pointer); ok {
		return rw.Render(x)
	}
	return "&" + rw.Render(x)
}

func isNil(e ast.Expr) bool { return rw.Info.Types[rw.Unparen(e)].IsNil() }

// flow records that e flows into s, and what e becomes when s is converted.
func flow(e ast.Expr, s *slot) {
	k := view(slotType(s.obj))
	if isNil(e) {
		return
	}
	if o := of(e); o != nil {
		union(s, o)
		flows[rw.Unparen(e)] = true
		return
	}
	if x := concrete(e, k); x != nil {
		into[rw.Unparen(e)] = s
		return
	}
	poison(s, "gets another value", e)
}

var (
	flows = map[ast.Expr]bool{}  // reads of a slot that flow into a slot
	into  = map[ast.Expr]*slot{} // x.asListT() that flows into a slot
)

func slotType(o types.Object) types.Type {
	if f, ok := o.(*types.Func); ok {
		return f.Type().(*types.Signature).Results().At(0).Type()
	}
	return o.Type()
}

func add(o types.Object) *slot {
	if o == nil || view(slotType(o)) == nil {
		return nil
	}
	o = origin(o)
	if slots[o] == nil {
		slots[o] = &slot{obj: o}
	}
	return slots[o]
}

func collect() {
	for _, f := range rw.Files {
		ast.Inspect(f, func(n ast.Node) bool {
			if it, ok := n.(*ast.InterfaceType); ok {
				for _, m := range it.Methods.List {
					for _, id := range m.Names {
						inIface[id.Name] = true
					}
				}
			}
			return true
		})
	}
	for _, f := range rw.Files {
		if !generated(f) {
			continue
		}
		for _, d := range f.Decls {
			switch d := d.(type) {
			case *ast.FuncDecl:
				fn := rw.Info.Defs[d.Name].(*types.Func)
				decls[fn] = d
				sg := fn.Type().(*types.Signature)
				why := ""
				if d.Recv != nil && inIface[fn.Name()] {
					why = "a method of an interface"
				} else if d.Body == nil {
					why = "no body"
				}
				if sg.Results().Len() == 1 {
					if s := add(fn); s != nil && why != "" {
						poison(s, why, d)
					}
				}
				for k := 0; k < sg.Params().Len(); k++ {
					if s := add(sg.Params().At(k)); s != nil && (why != "" || sg.Variadic()) {
						poison(s, why+" (parameter)", d)
					}
				}
				if d.Body != nil {
					vars(d.Body)
				}
			case *ast.GenDecl:
				vars(d)
			}
		}
	}
}

// vars makes slots of the variables and fields declared in n.
func vars(n ast.Node) {
	ast.Inspect(n, func(n ast.Node) bool {
		switch x := n.(type) {
		case *ast.StructType:
			for _, f := range x.Fields.List {
				for _, id := range f.Names {
					add(rw.Info.Defs[id])
				}
			}
		case *ast.Ident:
			if v, ok := rw.Info.Defs[x].(*types.Var); ok && !v.IsField() {
				if s := add(v); s != nil {
					switch p := rw.Parent[x].(type) {
					case *ast.ValueSpec:
					case *ast.AssignStmt:
						if p.Tok != token.DEFINE || len(p.Lhs) != len(p.Rhs) {
							poison(s, "declared by a call with several results", x)
						}
					default:
						poison(s, "declared in another way", x)
					}
				}
			}
		}
		return true
	})
}

// enclosing is the function whose return statement r is; nil for a function literal.
func enclosing(r ast.Node) *types.Func {
	for u := rw.Parent[r]; u != nil; u = rw.Parent[u] {
		switch f := u.(type) {
		case *ast.FuncLit:
			return nil
		case *ast.FuncDecl:
			return rw.Info.Defs[f.Name].(*types.Func)
		}
	}
	return nil
}

func flowsOf(n ast.Node) bool {
	switch x := n.(type) {
	case *ast.ReturnStmt:
		if f := enclosing(x); f != nil && slots[f] != nil && len(x.Results) == 1 {
			flow(x.Results[0], slots[f])
		}
	case *ast.ValueSpec:
		for k, id := range x.Names {
			if s := slots[rw.Info.Defs[id]]; s != nil && len(x.Values) > 0 {
				if len(x.Values) == len(x.Names) {
					flow(x.Values[k], s)
				} else {
					poison(s, "several results", x)
				}
			}
		}
	case *ast.AssignStmt:
		for k, l := range x.Lhs {
			var s *slot
			if id, ok := l.(*ast.Ident); ok && rw.Info.Defs[id] != nil {
				s = slots[rw.Info.Defs[id]]
			} else {
				s = of(l)
			}
			if s == nil {
				continue
			}
			written[rw.Unparen(l)] = true
			if len(x.Lhs) != len(x.Rhs) {
				poison(s, "several results", x)
			} else {
				flow(x.Rhs[k], s)
			}
		}
	case *ast.RangeStmt:
		for _, l := range []ast.Expr{x.Key, x.Value} {
			if l != nil {
				if s := of(l); s != nil {
					poison(s, "a loop variable", x)
				}
			}
		}
	case *ast.UnaryExpr:
		if x.Op == token.AND {
			if s := of(x.X); s != nil {
				poison(s, "its address is taken", x)
			}
		}
	case *ast.CompositeLit:
		st, ok := typ(x).Underlying().(*types.Struct)
		if !ok {
			break
		}
		for k, e := range x.Elts {
			if kv, ok := e.(*ast.KeyValueExpr); ok {
				if v, ok := rw.Info.Uses[kv.Key.(*ast.Ident)].(*types.Var); ok && slots[v.Origin()] != nil {
					flow(kv.Value, slots[v.Origin()])
				}
			} else if s := slots[st.Field(k).Origin()]; s != nil {
				flow(e, s)
			}
		}
	case *ast.CallExpr:
		if f := callee(x); f != nil {
			ps := f.Type().(*types.Signature).Params()
			for k := 0; k < ps.Len(); k++ {
				if s := slots[ps.At(k)]; s != nil {
					if len(x.Args) != ps.Len() {
						poison(s, "f(g())", x)
					} else {
						flow(x.Args[k], s)
					}
				}
			}
		}
	case *ast.Ident:
		// A function used as a value.
		if f, ok := rw.Info.Uses[x].(*types.Func); ok {
			var e ast.Node = x
			if s, ok := rw.Parent[e].(*ast.SelectorExpr); ok && s.Sel == x {
				e = s
			}
			switch p := rw.Parent[e].(type) {
			case *ast.IndexExpr:
				if p.X == e {
					e = p
				}
			case *ast.IndexListExpr:
				e = p
			}
			if c, ok := rw.Parent[e].(*ast.CallExpr); !ok || c.Fun != e {
				f = f.Origin()
				if s := slots[f]; s != nil {
					poison(s, "its method value is used", x)
				}
				for k, ps := 0, f.Type().(*types.Signature).Params(); k < ps.Len(); k++ {
					if s := slots[ps.At(k)]; s != nil {
						poison(s, "its method value is used", x)
					}
				}
			}
		}
	}
	return true
}

var written = map[ast.Expr]bool{}

func ok(s *slot) bool { return s != nil && s.root().bad == "" }

// key is k when a is k boxed as an Object, for a map with keys of type t.
func key(a ast.Expr, t types.Type) ast.Expr {
	c, isCall := rw.Unparen(a).(*ast.CallExpr)
	if !isCall {
		return nil
	}
	var k ast.Expr
	switch f := rw.Text(c.Fun); {
	case len(c.Args) == 1 && (f == "boxT_" || f == "strobj_"):
		k = c.Args[0]
	case len(c.Args) == 0 && strings.HasSuffix(f, ".box_"):
		k = c.Fun.(*ast.SelectorExpr).X
	}
	if k == nil || !types.Identical(typ(k), t) {
		return nil
	}
	return k
}

func rewrite(n ast.Node) bool {
	e, isExpr := n.(ast.Expr)
	if !isExpr {
		return true
	}
	if s := into[e]; s != nil && ok(s) {
		x := concrete(e, view(slotType(s.obj)))
		rw.Rewrite[e] = func() string { return concreteText(x) }
		count["values"]++
		return true
	}
	switch e.(type) {
	case *ast.Ident, *ast.SelectorExpr, *ast.CallExpr:
	default:
		return true
	}
	s := of(e)
	if p, isSel := rw.Parent[e].(*ast.SelectorExpr); isSel && p.Sel == e {
		return true
	}
	if kv, isKV := rw.Parent[e].(*ast.KeyValueExpr); isKV && kv.Key == e {
		return true
	}
	if !ok(s) || flows[e] || written[e] {
		return true
	}
	k := view(slotType(s.obj))
	switch p := rw.Up(e).(type) {
	case *ast.BinaryExpr:
		if isNil(p.X) || isNil(p.Y) {
			return true
		}
	case *ast.SelectorExpr:
		c, isCall := rw.Parent[p].(*ast.CallExpr)
		if !isCall || c.Fun != ast.Expr(p) {
			break
		}
		if m := k.calls[p.Sel.Name]; m != "" {
			rw.Rewrite[p.Sel] = func() string { return m }
			count["calls"]++
			return true
		}
		if k.conc == "TMap" {
			kt := named(typ(e)).TypeArgs().At(0)
			switch p.Sel.Name {
			case "get_t":
				if a := key(c.Args[0], kt); a != nil {
					rw.Rewrite[p.Sel] = func() string { return "Get" }
					rw.Rewrite[c.Args[0]] = func() string { return rw.Render(a) }
					count["calls"]++
					return true
				}
			case "keySet_t":
				rw.Rewrite[p.Sel] = func() string { return "keySetT" }
				count["calls"]++
				return true
			case "values_t":
				rw.Rewrite[p.Sel] = func() string { return "valuesT" }
				count["calls"]++
				return true
			}
		}
	case *ast.CallExpr:
		name, _, _ := strings.Cut(rw.Text(p.Fun), "[")
		if name == "jeachOf_" && k.conc != "TMap" {
			rw.Rewrite[p] = func() string { return self(e) + ".each()" }
			count["loops"]++
			return true
		}
		if name == "elemsT_" && k.conc != "TMap" {
			if _, isRange := rw.Parent[p].(*ast.RangeStmt); isRange {
				rw.Rewrite[p] = func() string { return self(e) + ".All()" }
				count["loops"]++
				return true
			}
		}
	}
	rw.Rewrite[e] = func() string { return self(e) + "." + k.as + "()" }
	count["as a view"]++
	return true
}

func self(e ast.Expr) string { return rw.RenderChildren(e) }

// types_ rewrites the declared types of the converted slots.
func types_(n ast.Node) bool {
	set := func(t ast.Expr, o types.Object) {
		if t == nil || !ok(slots[origin(o)]) {
			return
		}
		x, isIdx := t.(*ast.IndexExpr)
		var id ast.Expr
		if isIdx {
			id = x.X
		} else {
			id = t.(*ast.IndexListExpr).X
		}
		c := kinds[id.(*ast.Ident).Name].conc
		rw.Rewrite[id] = func() string { return "*" + c }
		count["declarations"]++
	}
	switch x := n.(type) {
	case *ast.FuncDecl:
		if x.Type.Results != nil && len(x.Type.Results.List) == 1 {
			set(x.Type.Results.List[0].Type, rw.Info.Defs[x.Name])
		}
	case *ast.Field:
		if len(x.Names) > 0 && slots[origin(rw.Info.Defs[x.Names[0]])] != nil {
			set(x.Type, rw.Info.Defs[x.Names[0]])
		}
	case *ast.ValueSpec:
		if x.Type != nil && slots[rw.Info.Defs[x.Names[0]]] != nil {
			set(x.Type, rw.Info.Defs[x.Names[0]])
		}
	}
	return true
}

func main() {
	rw.Load(os.Args[len(os.Args)-1])
	collect()
	for _, f := range rw.Files {
		ast.Inspect(f, flowsOf)
	}
	bad := map[string]int{}
	for o, s := range slots {
		if !ok(s) {
			why := s.root().bad
			if os.Getenv("CONCRET_WHY") != "" {
				fmt.Fprintln(os.Stderr, o.Name(), "<-", why)
			}
			if i := strings.LastIndex(why, " "); i > 0 && strings.Contains(why, ".go:") {
				why = why[:i]
			}
			bad[why]++
		}
	}
	for _, f := range rw.Files {
		ast.Inspect(f, types_)
		ast.Inspect(f, rewrite)
	}
	fmt.Fprintf(os.Stderr, "concret: %d slots; left: %v\nconcret: %v\n", len(slots), bad, count)
	if os.Args[1] != "-n" {
		fmt.Fprintf(os.Stderr, "concret: files changed: %d\n", rw.SaveChecked())
	}
}
