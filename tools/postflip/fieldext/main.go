// fieldext moves fields that most objects of a class never set out of the class, into a record of
// their own that is made when one of them is first given another value than its first:
//
//	type C struct {                        type C struct {
//		a    int32                             a    int32
//		rare *T               ->               ext_ *C_ext_ // see its fields (post-flip)
//		n    int32                         }
//	}                                      type C_ext_ struct { rare *T; n int32 }
//	x.rare                ->               x.rare_x_()
//	x.rare = v            ->               x.set_rare_x_(v)
//	x.n++                 ->               x.extOf_C_().n++
//
// A field starts with the zero of its type, or with the value named after it (field=value, an
// expression without effects that is always the same value, which the constructor assigned): reading
// it while there is no record gives that value, and giving it that value makes no record. What the method
// zero_C assigned, before the constructor, is dropped.
//
// Checked here: the class has no type parameters; the fields are named in no composite literal;
// no object of the class, or of one that contains it, is copied; the values can be compared.
//
// usage: fieldext Class:field,field=value,... ... <dir of package closure>
package main

import (
	"bytes"
	"fmt"
	"go/ast"
	"go/token"
	"go/types"
	"os"
	"strings"

	"postflip/rw"
)

func main() {
	args := os.Args[1:]
	rw.WithTests = true
	rw.Load(args[len(args)-1])
	for _, a := range args[:len(args)-1] {
		name, fields, ok := strings.Cut(a, ":")
		if !ok {
			fmt.Fprintf(os.Stderr, "fieldext: %s: no fields\n", a)
			os.Exit(1)
		}
		class(name, strings.Split(fields, ","))
	}
	fmt.Fprintf(os.Stderr, "fieldext: files changed: %d\n", rw.SaveChecked())
}

func fail(n ast.Node, format string, a ...any) {
	fmt.Fprintf(os.Stderr, "fieldext: %s: %s\n", rw.Fset.Position(n.Pos()), fmt.Sprintf(format, a...))
	os.Exit(1)
}

type field struct {
	name, typ, first string // first: the value of a new object
	node             *ast.Field
	obj              types.Object
}

func class(name string, specs []string) {
	obj := rw.Pkg.Scope().Lookup(name)
	if obj == nil {
		fmt.Fprintf(os.Stderr, "fieldext: no class %s\n", name)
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
	st, ok := ts.Type.(*ast.StructType)
	if !ok || ts.TypeParams != nil {
		fail(ts, "%s is no struct, or has type parameters", name)
	}
	var fs []*field
	for _, s := range specs {
		f := &field{}
		var given bool
		f.name, f.first, given = strings.Cut(s, "=")
		for _, n := range st.Fields.List {
			if len(n.Names) == 1 && n.Names[0].Name == f.name {
				f.node, f.obj = n, rw.Info.Defs[n.Names[0]]
			}
		}
		if f.node == nil {
			for _, n := range st.Fields.List {
				if len(n.Names) == 1 && n.Names[0].Name == "ext_" {
					fmt.Fprintf(os.Stderr, "fieldext: %s: done before\n", name)
					return
				}
			}
			fail(ts, "%s has no field %s", name, f.name)
		}
		f.typ = rw.Text(f.node.Type)
		if !given {
			f.first = zero(f.obj.Type())
		}
		if f.first == "" || !types.Comparable(f.obj.Type()) {
			fail(f.node, "values of %s cannot be compared", f.name)
		}
		fs = append(fs, f)
	}
	noCopies(obj)

	reads, writes := 0, 0
	for _, f := range fs {
		f := f
		for _, id := range rw.UsesOf[f.obj] {
			sel, ok := rw.Parent[id].(*ast.SelectorExpr)
			if !ok {
				fail(id, "%s in a literal", f.name)
			}
			x := sel.X
			inPlace := func() string { return rw.Render(x) + ".extOf_" + name + "_()." + f.name }
			switch p := rw.Up(sel).(type) {
			case *ast.UnaryExpr:
				if p.Op == token.AND {
					writes++
					rw.Rewrite[sel] = inPlace
					continue
				}
			case *ast.IncDecStmt:
				writes++
				rw.Rewrite[sel] = inPlace
				continue
			case *ast.AssignStmt:
				if left := isLeft(p, sel); left && (len(p.Lhs) != 1 || p.Tok != token.ASSIGN) {
					writes++
					rw.Rewrite[sel] = inPlace
					continue
				} else if left && inZero(p, name) {
					rw.Rewrite[p] = func() string { return rw.Del }
					continue
				} else if left {
					writes++
					rw.Rewrite[p] = func() string {
						return rw.Render(x) + ".set_" + f.name + "_x_(" + rw.Render(p.Rhs[0]) + ")"
					}
					continue
				}
			}
			reads++
			rw.Rewrite[sel] = func() string { return rw.Render(x) + "." + f.name + "_x_()" }
		}
	}

	line := func(n *ast.Field) string { return comments(n) + "\t" + rw.RenderChildren(n) + lineRest(n) }
	rw.Rewrite[st] = func() string {
		var b strings.Builder
		b.WriteString("struct {\n")
		ext := false
		put := func() {
			if !ext {
				fmt.Fprintf(&b, "\text_ *%s_ext_ // of what few objects have; nil until one is set (post-flip)\n", name)
			}
			ext = true
		}
		for _, n := range st.Fields.List {
			if moved(fs, n) {
				put() // where the first of them was
				continue
			}
			b.WriteString(line(n))
		}
		b.WriteString("}")
		return b.String()
	}
	rw.Rewrite[decl] = func() string {
		var b strings.Builder
		b.WriteString(rw.RenderChildren(decl))
		fmt.Fprintf(&b, "\n\n// %s_ext_ holds the fields of a %s that few objects ever set (post-flip).\ntype %s_ext_ struct {\n", name, name, name)
		for _, f := range fs {
			b.WriteString(line(f.node))
		}
		fmt.Fprintf(&b, "}\n\n// extOf_%[1]s_ is the record to write to.\nfunc (this *%[1]s) extOf_%[1]s_() *%[1]s_ext_ {\n\tif this.ext_ == nil {\n\t\tthis.ext_ = &%[1]s_ext_{", name)
		sep := ""
		for _, f := range fs {
			if f.first != zero(f.obj.Type()) {
				fmt.Fprintf(&b, "%s%s: %s", sep, f.name, f.first)
				sep = ", "
			}
		}
		b.WriteString("}\n\t}\n\treturn this.ext_\n}\n")
		for _, f := range fs {
			fmt.Fprintf(&b, "\nfunc (this *%s) %s_x_() %s {\n\tif this.ext_ == nil {\n\t\treturn %s\n\t}\n\treturn this.ext_.%s\n}\n", name, f.name, f.typ, f.first, f.name)
			fmt.Fprintf(&b, "\nfunc (this *%s) set_%s_x_(v %s) {\n\tif this.ext_ != nil || v != %s {\n\t\tthis.extOf_%s_().%s = v\n\t}\n}\n", name, f.name, f.typ, f.first, name, f.name)
		}
		return strings.TrimSuffix(b.String(), "\n")
	}
	sizes := types.SizesFor("gc", "amd64")
	t := obj.Type().Underlying().(*types.Struct)
	var vars []*types.Var
	for i := 0; i < t.NumFields(); i++ {
		v := t.Field(i)
		for k, f := range fs {
			if f.obj == types.Object(v) {
				if v = nil; k == 0 {
					v = types.NewField(0, rw.Pkg, "ext_", types.Typ[types.UnsafePointer], false)
				}
				break
			}
		}
		if v != nil {
			vars = append(vars, v)
		}
	}
	fmt.Fprintf(os.Stderr, "fieldext: %s: %d to %d bytes; %d reads, %d writes\n", name, sizes.Sizeof(t), sizes.Sizeof(types.NewStruct(vars, nil)), reads, writes)
}

// comments are the lines of comments above n, and lineRest what follows it in its line.
func comments(n ast.Node) string {
	f := rw.Fset.File(n.Pos())
	src := rw.Src[f]
	end := bytes.LastIndexByte(src[:f.Offset(n.Pos())], '\n') + 1
	start := end
	for {
		prev := bytes.LastIndexByte(src[:start-1], '\n') + 1
		if !bytes.HasPrefix(bytes.TrimSpace(src[prev:start]), []byte("//")) {
			return string(src[start:end])
		}
		start = prev
	}
}

func lineRest(n ast.Node) string {
	f := rw.Fset.File(n.Pos())
	rest := rw.Src[f][f.Offset(n.End()):]
	return string(rest[:bytes.IndexByte(rest, '\n')+1])
}

func moved(fs []*field, n *ast.Field) bool {
	for _, f := range fs {
		if f.node == n {
			return true
		}
	}
	return false
}

// inZero: p is in zero_C, which gives strings the null string before the constructor runs. A record that
// is not there needs none of it: no one reads a field before the constructor gave it its first value.
func inZero(p ast.Node, class string) bool {
	for ; p != nil; p = rw.Parent[p] {
		if f, ok := p.(*ast.FuncDecl); ok {
			return f.Name.Name == "zero_"+class
		}
	}
	return false
}

func isLeft(p *ast.AssignStmt, e ast.Expr) bool {
	for _, l := range p.Lhs {
		if rw.Unparen(l) == e {
			return true
		}
	}
	return false
}

func zero(t types.Type) string {
	switch u := t.Underlying().(type) {
	case *types.Pointer, *types.Interface:
		return "nil"
	case *types.Basic:
		switch {
		case u.Info()&types.IsBoolean != 0:
			return "false"
		case u.Info()&types.IsNumeric != 0:
			return "0"
		case u.Info()&types.IsString != 0:
			return `""`
		}
	}
	return ""
}

// noCopies ends the run where an object of the class, or a struct that contains one, is copied.
func noCopies(class types.Object) {
	memo := map[types.Type]bool{}
	var contains func(t types.Type) bool
	contains = func(t types.Type) bool {
		if t == nil {
			return false
		}
		t = types.Unalias(t)
		if n, ok := t.(*types.Named); ok && n.Obj() == class {
			return true
		}
		if r, ok := memo[t]; ok {
			return r
		}
		memo[t] = false
		switch u := t.Underlying().(type) {
		case *types.Struct:
			for i := 0; i < u.NumFields(); i++ {
				if contains(u.Field(i).Type()) {
					memo[t] = true
				}
			}
		case *types.Array:
			memo[t] = contains(u.Elem())
		}
		return memo[t]
	}
	copied := func(e ast.Expr) {
		e = rw.Unparen(e)
		if _, lit := e.(*ast.CompositeLit); !lit && contains(rw.Info.TypeOf(e)) {
			fail(e, "an object that has a %s is copied", class.Name())
		}
	}
	for _, f := range rw.Files {
		ast.Inspect(f, func(n ast.Node) bool {
			switch n := n.(type) {
			case *ast.AssignStmt:
				for _, r := range n.Rhs {
					copied(r)
				}
			case *ast.ValueSpec:
				for _, r := range n.Values {
					copied(r)
				}
			case *ast.ReturnStmt:
				for _, r := range n.Results {
					copied(r)
				}
			case *ast.CallExpr:
				if tv, ok := rw.Info.Types[n.Fun]; ok && tv.IsType() {
					return true
				}
				if id, ok := n.Fun.(*ast.Ident); ok && (id.Name == "new" || id.Name == "make") {
					return true
				}
				for _, r := range n.Args {
					copied(r)
				}
			case *ast.CompositeLit:
				for _, r := range n.Elts {
					if kv, ok := r.(*ast.KeyValueExpr); ok {
						r = kv.Value
					}
					copied(r)
				}
			case *ast.RangeStmt:
				if n.Value != nil && contains(rw.Info.TypeOf(n.Value)) {
					fail(n, "an object that has a %s is copied", class.Name())
				}
			}
			return true
		})
	}
}
