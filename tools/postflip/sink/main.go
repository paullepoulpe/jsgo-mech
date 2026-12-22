// Command sink is a post-flip step: an object made before an if and used only in it is made in
// it, so that a path which does not need it does not allocate it.
//
//	var v *C = new_C(a, b)          ->   if cond {
//	if cond {                                var v *C = new_C(a, b)
//		... v ...                            ... v ...
//	}                                    }
//
// Proof obligations, checked here:
//
//   - The two statements are neighbours, the if has no else, and v is used only in its body.
//   - new_C only fills the object: it and what it calls assign to fields of the object under
//     construction, from its parameters, constants and conversions of them; it reads nothing
//     else, so making the object later, or not at all, is not observable.
//   - The arguments are local variables, parameters or constants that cond does not assign and
//     whose address is not taken anywhere.
//
// usage: sink [-n] <dir of package closure>
package main

import (
	"fmt"
	"go/ast"
	"go/token"
	"go/types"
	"os"
	"path/filepath"
	"strings"

	"postflip/rw"
)

var funcs = map[types.Object]*ast.FuncDecl{}
var memo = map[*ast.FuncDecl]int{} // 1 in progress or impure, 2 pure

func main() {
	rw.Load(os.Args[len(os.Args)-1])
	for _, f := range rw.Files {
		for _, d := range f.Decls {
			if fd, ok := d.(*ast.FuncDecl); ok && fd.Body != nil {
				funcs[rw.Info.Defs[fd.Name]] = fd
			}
		}
	}
	n := 0
	for _, f := range rw.Files {
		if !strings.HasPrefix(filepath.Base(rw.Fset.Position(f.Pos()).Filename), "g_") {
			continue
		}
		ast.Inspect(f, func(x ast.Node) bool {
			b, ok := x.(*ast.BlockStmt)
			if !ok {
				return true
			}
			for i := 0; i+1 < len(b.List); i++ {
				ds, ok := b.List[i].(*ast.DeclStmt)
				if !ok {
					continue
				}
				is, ok := b.List[i+1].(*ast.IfStmt)
				g, _ := ds.Decl.(*ast.GenDecl)
				if !ok || is.Init != nil || is.Else != nil || g.Tok != token.VAR || len(g.Specs) != 1 {
					continue
				}
				vs := g.Specs[0].(*ast.ValueSpec)
				if len(vs.Names) != 1 || len(vs.Values) != 1 || !makes(vs.Values[0], is.Cond) {
					continue
				}
				in := true
				for _, u := range rw.UsesOf[rw.Info.Defs[vs.Names[0]]] {
					in = in && u.Pos() > is.Body.Pos() && u.End() < is.Body.End()
				}
				if !in {
					continue
				}
				n++
				fmt.Fprintf(os.Stderr, "  %v: %s\n", rw.Fset.Position(ds.Pos()), rw.Text(vs.Values[0]))
				rw.Rewrite[ds] = func() string { return rw.Del }
				rw.Rewrite[is.Body] = func() string {
					return "{\n" + rw.Text(ds) + strings.TrimPrefix(rw.RenderChildren(is.Body), "{")
				}
			}
			return true
		})
	}
	fmt.Fprintf(os.Stderr, "sink: %d objects\n", n)
	if n > 0 && os.Args[1] != "-n" {
		fmt.Fprintf(os.Stderr, "sink: files changed: %d\n", rw.SaveChecked())
	}
}

// makes: e is new_C(args), new_C only fills the object, and cond changes no argument.
func makes(e, cond ast.Expr) bool {
	name, c := rw.CallName(e)
	if c == nil || !strings.HasPrefix(name, "new_") {
		return false
	}
	id, ok := c.Fun.(*ast.Ident)
	if !ok {
		return false
	}
	fd := funcs[rw.Info.Uses[id]]
	if fd == nil || !fills(fd) {
		return false
	}
	for _, a := range c.Args {
		switch a := rw.Unparen(a).(type) {
		case *ast.BasicLit:
		case *ast.Ident:
			v, ok := rw.Info.Uses[a].(*types.Var)
			if !ok {
				if rw.Info.Types[a].Value != nil || a.Name == "nil" {
					continue
				}
				return false
			}
			if v.Parent() == rw.Pkg.Scope() {
				return false
			}
			for _, u := range rw.UsesOf[v] {
				if x, ok := rw.Up(u).(*ast.UnaryExpr); ok && x.Op == token.AND {
					return false
				}
				if s, ok := rw.Up(u).(*ast.AssignStmt); ok && u.Pos() < s.TokPos {
					inCond := u.Pos() >= cond.Pos() && u.End() <= cond.End()
					if inCond || inLiteral(u, v) {
						return false
					}
				}
			}
		default:
			return false
		}
	}
	return true
}

// inLiteral: u is in a func literal that v is declared outside of.
func inLiteral(u ast.Node, v *types.Var) bool {
	for p := rw.Parent[u]; p != nil; p = rw.Parent[p] {
		if l, ok := p.(*ast.FuncLit); ok && (v.Pos() < l.Pos() || v.Pos() > l.End()) {
			return true
		}
	}
	return false
}

// fills: fd assigns only to fields of its object, from parameters and constants.
func fills(fd *ast.FuncDecl) bool {
	if m := memo[fd]; m != 0 {
		return m == 2
	}
	memo[fd] = 1
	params := map[types.Object]bool{}
	for _, f := range fd.Type.Params.List {
		for _, n := range f.Names {
			params[rw.Info.Defs[n]] = true
		}
	}
	for i, s := range fd.Body.List {
		switch s := s.(type) {
		case *ast.AssignStmt:
			if i == 0 && s.Tok == token.DEFINE && rw.Text(s.Lhs[0]) == "this" {
				u, ok := s.Rhs[0].(*ast.UnaryExpr)
				if !ok || u.Op != token.AND {
					return false
				}
				if l, ok := u.X.(*ast.CompositeLit); !ok || len(l.Elts) != 0 {
					return false
				}
				continue
			}
			if s.Tok != token.ASSIGN || len(s.Lhs) != 1 || !own(s.Lhs[0]) || !still(s.Rhs[0], params) {
				return false
			}
		case *ast.ExprStmt:
			c, ok := s.X.(*ast.CallExpr)
			if !ok {
				return false
			}
			f, ok := c.Fun.(*ast.SelectorExpr)
			if !ok || !own(f) {
				return false
			}
			m, ok := rw.Info.Uses[f.Sel].(*types.Func)
			if !ok || funcs[m.Origin()] == nil || !fills(funcs[m.Origin()]) {
				return false
			}
			for _, a := range c.Args {
				if !still(a, params) {
					return false
				}
			}
		case *ast.ReturnStmt:
			if len(s.Results) == 1 && rw.Text(s.Results[0]) != "this" {
				return false
			}
		default:
			return false
		}
	}
	memo[fd] = 2
	return true
}

// own: e is a chain of selections from `this` without a pointer read on the way that a
// constructor could not have set (embedded structs).
func own(e ast.Expr) bool {
	switch x := e.(type) {
	case *ast.SelectorExpr:
		if in, ok := x.X.(*ast.SelectorExpr); ok {
			if _, ptr := rw.Info.TypeOf(in).Underlying().(*types.Pointer); ptr {
				return false
			}
		}
		return own(x.X)
	case *ast.Ident:
		return x.Name == "this"
	}
	return false
}

// still: evaluating e reads only parameters, constants and the object itself, and calls nothing.
func still(e ast.Expr, params map[types.Object]bool) bool {
	switch x := rw.Unparen(e).(type) {
	case *ast.BasicLit:
		return true
	case *ast.Ident:
		return x.Name == "this" || x.Name == "nil" || params[rw.Info.Uses[x]] || rw.Info.Types[x].Value != nil
	case *ast.UnaryExpr:
		return x.Op == token.AND && own(x.X)
	}
	return false
}
