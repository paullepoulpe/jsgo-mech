// Command constbits is a post-flip step after vdispatch: a virtual method that answers false or null
// for most classes of a hierarchy answers without a dynamic call for those.
//
// Java asks a type what it is by virtual methods (isUnionType, toMaybeFunctionType, ...): the base
// class returns false or null, the class meant overrides. HotSpot inlines the usual answers; Go
// calls through the interface each time. For each such method of a root class R listed in
// roots.txt, one bit says that the class of the object answers with the constant:
//
//	const R_const_isUnknownType uint64 = 1 << 3
//	const X_const_ = R_const_isUnknownType | ...       for each class X of the hierarchy
//
//	func new_X(...) *X { this := &X{}; this.self_ = this; this.const_ = X_const_; ... }
//
//	func (this *R) isUnknownType() bool {
//		if this.const_&R_const_isUnknownType != 0 {
//			return false
//		}
//		return this.self_.isUnknownType_impl()
//	}
//
// Which classes have the bit is read off the declarations: the method that X's method set has under
// the name m_impl is a body of the one statement `return false` or `return nil`, so the answer is
// the same and nothing else happened in it. const_ is set where self_ is set, at once after it, so
// a call made during construction gets the same answer too. A method is taken when at least
// half of the classes answer with the constant, up to 64 of them.
//
// The tool stops when self_ of the hierarchy is assigned in any other way than `this.self_ = this`.
//
// usage: constbits [-n] <dir of package closure>   (CONSTBITS_ROOTS: another list, for the test)
package main

import (
	_ "embed"
	"fmt"
	"go/ast"
	"go/types"
	"os"
	"regexp"
	"sort"
	"strings"

	"postflip/rw"
)

//go:embed roots.txt
var list string

var (
	decls = map[*types.Func]*ast.FuncDecl{}
	disp  = regexp.MustCompile(`^return this\.self_\.(\w+)_impl\(([\w, ]*)\)$`)
	konst = regexp.MustCompile(`^return (?:bool\()?(false|nil)\)?$`)
	stop  []string
)

func fail(n ast.Node, why string) {
	stop = append(stop, fmt.Sprintf("%s: %s", rw.Fset.Position(n.Pos()), why))
}

// recv is the class that method d belongs to.
func recv(d *ast.FuncDecl) *types.Named {
	if d.Recv == nil {
		return nil
	}
	return class(rw.Info.TypeOf(d.Recv.List[0].Type))
}

func class(t types.Type) *types.Named {
	if p, ok := types.Unalias(t).(*types.Pointer); ok {
		n, _ := types.Unalias(p.Elem()).(*types.Named)
		return n
	}
	return nil
}

// extends reports that c is r or embeds a class that extends r.
func extends(c, r *types.Named) bool {
	if c == nil {
		return false
	}
	if c == r {
		return true
	}
	st, ok := c.Underlying().(*types.Struct)
	for k := 0; ok && k < st.NumFields(); k++ {
		if n, isNamed := types.Unalias(st.Field(k).Type()).(*types.Named); isNamed && st.Field(k).Embedded() && extends(n, r) {
			return true
		}
	}
	return false
}

// constant is the value that method m_impl of an object of class c returns, "" when not constant.
func constant(c *types.Named, m string) string {
	o, _, _ := types.LookupFieldOrMethod(types.NewPointer(c), true, rw.Pkg, m+"_impl")
	f, _ := o.(*types.Func)
	if f == nil || decls[f.Origin()] == nil {
		return ""
	}
	b := decls[f.Origin()].Body
	if b == nil || len(b.List) != 1 {
		return ""
	}
	if k := konst.FindStringSubmatch(rw.Text(b.List[0])); k != nil {
		return k[1]
	}
	return ""
}

type set struct {
	n    ast.Node
	name string
}

func root(r *types.Named) {
	name := r.Obj().Name()
	st := r.Underlying().(*types.Struct)
	for k := 0; k < st.NumFields(); k++ {
		if st.Field(k).Name() == "const_" {
			return // done
		}
	}
	// The classes, by where their objects get self_.
	sets := map[*types.Named][]set{}
	for _, f := range rw.Files {
		ast.Inspect(f, func(n ast.Node) bool {
			switch x := n.(type) {
			case *ast.KeyValueExpr:
				if id, ok := x.Key.(*ast.Ident); ok && id.Name == "self_" {
					if lit, ok := rw.Parent[x].(*ast.CompositeLit); ok && extends(class(types.NewPointer(rw.Info.TypeOf(lit))), r) {
						fail(x, "self_ set in a literal")
					}
				}
			case *ast.AssignStmt:
				for k, l := range x.Lhs {
					s, ok := l.(*ast.SelectorExpr)
					if !ok || s.Sel.Name != "self_" {
						continue
					}
					c := class(rw.Info.TypeOf(s.X))
					if !extends(c, r) {
						continue
					}
					if len(x.Lhs) != 1 || rw.Text(s.X) != rw.Text(x.Rhs[k]) {
						fail(x, "self_ set to something else: "+rw.Text(x))
						continue
					}
					sets[c] = append(sets[c], set{x, rw.Text(s.X)})
				}
			}
			return true
		})
	}
	var classes []*types.Named
	for c := range sets {
		classes = append(classes, c)
	}
	sort.Slice(classes, func(i, j int) bool { return classes[i].Obj().Name() < classes[j].Obj().Name() })
	// The methods.
	has := map[*types.Named][]string{}
	var bits []string
	for _, f := range rw.Files {
		for _, d := range f.Decls {
			d, ok := d.(*ast.FuncDecl)
			if !ok || recv(d) != r || d.Body == nil || len(d.Body.List) != 1 || len(d.Recv.List[0].Names) == 0 {
				continue
			}
			m := disp.FindStringSubmatch(rw.Text(d.Body.List[0]))
			if m == nil || m[1] != d.Name.Name || constant(r, m[1]) == "" {
				continue
			}
			v, n := constant(r, m[1]), 0
			for _, c := range classes {
				if constant(c, m[1]) == v {
					n++
				}
			}
			if 2*n < len(classes) {
				continue
			}
			if len(bits) == 64 {
				fmt.Fprintf(os.Stderr, "constbits: %s: no bit left for %s\n", name, m[1])
				continue
			}
			for _, c := range classes {
				if constant(c, m[1]) == v {
					has[c] = append(has[c], name+"_const_"+m[1])
				}
			}
			bits = append(bits, m[1])
			ret, bit := d.Body.List[0], name+"_const_"+m[1]
			rw.Rewrite[ret] = func() string {
				return "if this.const_&" + bit + " != 0 {\n\t\treturn " + v + "\n\t}\n\t" + rw.RenderChildren(ret)
			}
		}
	}
	for _, c := range classes {
		for _, s := range sets[c] {
			s, c := s, c
			rw.Rewrite[s.n] = func() string {
				return rw.RenderChildren(s.n) + "\n\t" + s.name + ".const_ = " + c.Obj().Name() + "_const_"
			}
		}
	}
	// The field and the constants, at the class.
	for _, f := range rw.Files {
		for _, d := range f.Decls {
			d, ok := d.(*ast.GenDecl)
			if !ok || len(d.Specs) != 1 {
				continue
			}
			t, ok := d.Specs[0].(*ast.TypeSpec)
			if !ok || rw.Info.Defs[t.Name] != types.Object(r.Obj()) {
				continue
			}
			first := t.Type.(*ast.StructType).Fields.List[0]
			rw.Rewrite[first] = func() string {
				return rw.RenderChildren(first) + "\n\tconst_ uint64 // the methods whose answer is the constant for this class (post-flip constbits)"
			}
			rw.Rewrite[d] = func() string {
				var b strings.Builder
				b.WriteString(rw.RenderChildren(d) + "\n\n// " + name + "_const_m: method m answers with its constant (false or null).\nconst (\n")
				for k, m := range bits {
					if k == 0 {
						fmt.Fprintf(&b, "\t%s_const_%s uint64 = 1 << iota\n", name, m)
					} else {
						fmt.Fprintf(&b, "\t%s_const_%s\n", name, m)
					}
				}
				b.WriteString(")\n\n// X_const_: the methods for which class X answers with the constant.\nconst (\n")
				for _, c := range classes {
					v := strings.Join(has[c], " | ")
					if v == "" {
						v = "0"
					}
					fmt.Fprintf(&b, "\t%s_const_ = %s\n", c.Obj().Name(), v)
				}
				b.WriteString(")")
				return b.String()
			}
		}
	}
	fmt.Fprintf(os.Stderr, "constbits: %s: %d classes, %d methods: %s\n", name, len(classes), len(bits), strings.Join(bits, " "))
}

func main() {
	if f := os.Getenv("CONSTBITS_ROOTS"); f != "" {
		b, err := os.ReadFile(f)
		if err != nil {
			panic(err)
		}
		list = string(b)
	}
	rw.Load(os.Args[len(os.Args)-1])
	for _, f := range rw.Files {
		for _, d := range f.Decls {
			if d, ok := d.(*ast.FuncDecl); ok {
				decls[rw.Info.Defs[d.Name].(*types.Func)] = d
			}
		}
	}
	for _, r := range strings.Fields(list) {
		root(rw.Pkg.Scope().Lookup(r).Type().(*types.Named))
	}
	for _, s := range stop {
		fmt.Fprintln(os.Stderr, "constbits: stopped:", s)
	}
	if len(stop) > 0 {
		os.Exit(1)
	}
	if os.Args[1] != "-n" {
		fmt.Fprintf(os.Stderr, "constbits: files changed: %d\n", rw.SaveChecked())
	}
}
