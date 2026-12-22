// Command iife is a post-flip step: a func literal called where it stands becomes the statements
// it holds. j2go writes one for a Java expression that Go has only as a statement (?:, a switch
// expression, an assignment inside an expression).
//
//	return func() T { S }()         ->   S
//	var x T = func() T {            ->   var x T
//		if c {                       if c {
//			return a                     x = a
//		}                            } else {
//		return b                         x = b
//	}()                              }
//	x = func() T { ... }()          ->   the same without the declaration
//
// Proof obligations, checked here:
//
//   - The literal has no parameter and one result, whose type is identical to the result of the
//     function around the return, or to x's type: every value is converted as before.
//   - The literal holds no defer, no recover and no label (of its own body, not of a literal in
//     it): its end is not observable, and its return is the return of what is around it.
//   - For x: every return is in tail position (the last statement, or the end of a branch of an
//     if or switch that is last), so nothing runs after the assignment that takes its place; the
//     literal does not name x where x is declared (another x is meant there), and x is a local
//     variable, or a field of the receiver.
//   - S keeps its own block when it declares a name (it could clash with one beside it).
//
// usage: iife [-n] <dir of package closure>
package main

import (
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

func main() {
	report := len(os.Args) > 2 && os.Args[1] == "-n"
	rw.Load(os.Args[len(os.Args)-1])
	left := map[string]int{}
	nret, nset := 0, 0
	for _, f := range rw.Files {
		if !strings.HasPrefix(filepath.Base(rw.Fset.Position(f.Pos()).Filename), "g_") {
			continue
		}
		ast.Inspect(f, func(n ast.Node) bool {
			switch s := n.(type) {
			case *ast.ReturnStmt:
				if len(s.Results) != 1 || done[s] {
					return true
				}
				lit, res := called(s.Results[0])
				if lit == nil {
					return true
				}
				if why := plain(lit); why != "" {
					left["return: "+why]++
					return true
				}
				sig := around(s)
				if sig == nil || sig.Results().Len() != 1 || sig.Results().At(0).Name() != "" || !types.Identical(sig.Results().At(0).Type(), res) {
					left["return: another result type"]++
					return true
				}
				nret++
				rw.Rewrite[s] = func() string { return body(s, lit.Body) }
			case *ast.DeclStmt:
				g, ok := s.Decl.(*ast.GenDecl)
				if !ok || g.Tok != token.VAR || len(g.Specs) != 1 {
					return true
				}
				v := g.Specs[0].(*ast.ValueSpec)
				if len(v.Names) != 1 || len(v.Values) != 1 {
					return true
				}
				lit, res := called(v.Values[0])
				if lit == nil {
					return true
				}
				o := rw.Info.Defs[v.Names[0]]
				if why := assignable(lit, res, o); why != "" {
					left["var: "+why]++
					return true
				}
				nset++
				x := v.Names[0].Name
				t := rw.Text(lit.Type.Results.List[0].Type)
				if v.Type != nil {
					t = rw.Text(v.Type)
				}
				tail(lit.Body.List, x)
				rw.Rewrite[s] = func() string { return "var " + x + " " + t + "\n" + block(lit.Body.List, x) }
			case *ast.AssignStmt:
				if len(s.Lhs) != 1 || len(s.Rhs) != 1 || s.Tok != token.ASSIGN && s.Tok != token.DEFINE {
					return true
				}
				lit, res := called(s.Rhs[0])
				if lit == nil {
					return true
				}
				switch rw.Parent[s].(type) {
				case *ast.BlockStmt, *ast.CaseClause:
				default:
					left["assignment: part of another statement"]++
					return true
				}
				x, decl := "", ""
				var o types.Object
				switch l := s.Lhs[0].(type) {
				case *ast.Ident:
					x = l.Name
					if s.Tok == token.DEFINE {
						o = rw.Info.Defs[l]
						decl = "var " + x + " " + rw.Text(lit.Type.Results.List[0].Type) + "\n"
					} else if v, ok := rw.Info.Uses[l].(*types.Var); !ok || v.Parent() == rw.Pkg.Scope() {
						x = ""
					}
				case *ast.SelectorExpr:
					if id, ok := l.X.(*ast.Ident); ok && id.Name == "this" {
						x = rw.Text(l)
					}
				}
				if x == "" || x == "_" {
					left["assignment: not to a local variable or a field of this"]++
					return true
				}
				why := assignable(lit, res, o)
				if why == "" && !types.Identical(rw.Info.TypeOf(s.Lhs[0]), res) {
					why = "another type"
				}
				if why != "" {
					left["assignment: "+why]++
					return true
				}
				nset++
				tail(lit.Body.List, x)
				rw.Rewrite[s] = func() string { return decl + block(lit.Body.List, x) }
			}
			return true
		})
	}
	keys := []string{}
	for k := range left {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	for _, k := range keys {
		fmt.Fprintf(os.Stderr, "  left: %4d %s\n", left[k], k)
	}
	fmt.Fprintf(os.Stderr, "iife: %d returned literals, %d assigned ones\n", nret, nset)
	if report || nret+nset == 0 {
		return
	}
	fmt.Fprintf(os.Stderr, "iife: files changed: %d\n", rw.SaveChecked())
}

// called is the literal that e calls without arguments, and its one result's type.
func called(e ast.Expr) (*ast.FuncLit, types.Type) {
	c, ok := rw.Unparen(e).(*ast.CallExpr)
	if !ok || len(c.Args) != 0 {
		return nil, nil
	}
	lit, ok := rw.Unparen(c.Fun).(*ast.FuncLit)
	if !ok {
		return nil, nil
	}
	sig := rw.Info.TypeOf(lit).(*types.Signature)
	if sig.Params().Len() != 0 || sig.Results().Len() != 1 || sig.Results().At(0).Name() != "" {
		return nil, nil
	}
	return lit, sig.Results().At(0).Type()
}

// own visits the nodes of b that belong to its function, not to a literal in it.
func own(b *ast.BlockStmt, f func(n ast.Node)) {
	ast.Inspect(b, func(n ast.Node) bool {
		if n != nil {
			f(n)
		}
		_, lit := n.(*ast.FuncLit)
		return !lit
	})
}

func plain(lit *ast.FuncLit) string {
	why := ""
	own(lit.Body, func(n ast.Node) {
		switch n := n.(type) {
		case *ast.DeferStmt:
			why = "defers"
		case *ast.LabeledStmt:
			why = "has a label"
		case *ast.Ident:
			if n.Name == "recover" {
				why = "recovers"
			}
		}
	})
	return why
}

func assignable(lit *ast.FuncLit, res types.Type, declared types.Object) string {
	if why := plain(lit); why != "" {
		return why
	}
	if declared != nil {
		if !types.Identical(declared.Type(), res) {
			return "another type"
		}
		named := false
		ast.Inspect(lit.Body, func(n ast.Node) bool {
			if id, ok := n.(*ast.Ident); ok && id.Name == declared.Name() {
				named = true
			}
			return true
		})
		if named {
			return "names a variable like it"
		}
		for _, u := range rw.UsesOf[declared] {
			for p := rw.Parent[u]; p != nil && p.Pos() > declared.Pos(); p = rw.Parent[p] {
				if _, ok := p.(*ast.FuncLit); ok {
					return "captured by a literal (by value only while it is assigned once)"
				}
			}
		}
	}
	all := 0
	own(lit.Body, func(n ast.Node) {
		if _, ok := n.(*ast.ReturnStmt); ok {
			all++
		}
	})
	if n, ok := count(lit.Body.List); !ok || n != all {
		return "a return that is not last"
	}
	return ""
}

// count is the number of returns of l in tail position, when every way through l ends in one.
func count(l []ast.Stmt) (int, bool) {
	if len(l) == 0 {
		return 0, false
	}
	n := 0
	for i, s := range l[:len(l)-1] {
		// if c { ...; return a }; the rest   (the rest becomes the else)
		if f, ok := s.(*ast.IfStmt); ok && f.Else == nil {
			if m, ok := count(f.Body.List); ok {
				r, ok := count(l[i+1:])
				return n + m + r, ok
			}
		}
	}
	switch s := l[len(l)-1].(type) {
	case *ast.ReturnStmt:
		return 1, true
	case *ast.BlockStmt:
		return count(s.List)
	case *ast.IfStmt:
		a, ok := count(s.Body.List)
		if !ok || s.Else == nil {
			return 0, false
		}
		b, ok := count([]ast.Stmt{s.Else})
		return a + b, ok
	case *ast.SwitchStmt:
		return clauses(s.Body)
	case *ast.TypeSwitchStmt:
		return clauses(s.Body)
	case *ast.ExprStmt:
		if c, ok := s.X.(*ast.CallExpr); ok {
			if id, ok := c.Fun.(*ast.Ident); ok && id.Name == "panic" {
				return 0, true
			}
		}
	}
	return 0, false
}

func clauses(b *ast.BlockStmt) (int, bool) {
	n, def := 0, false
	for _, c := range b.List {
		cc := c.(*ast.CaseClause)
		def = def || cc.List == nil
		m, ok := count(cc.Body)
		if !ok {
			return 0, false
		}
		n += m
	}
	return n, def
}

// tail registers x = e for every return e in tail position of l; the statements after an if that
// returns move into its else.
func tail(l []ast.Stmt, x string) {
	for i, s := range l[:len(l)-1] {
		if f, ok := s.(*ast.IfStmt); ok && f.Else == nil {
			if _, ok := count(f.Body.List); ok {
				nested(f.Body, x)
				rest := l[i+1:]
				tail(rest, x)
				rw.Rewrite[f] = func() string {
					if g, ok := rest[0].(*ast.IfStmt); ok && len(rest) == 1 {
						return rw.RenderChildren(f) + " else " + rw.Render(g)
					}
					return rw.RenderChildren(f) + " else {\n" + stmts(rest, x) + "\n}"
				}
				return
			}
		}
	}
	switch s := l[len(l)-1].(type) {
	case *ast.ReturnStmt:
		e := s.Results[0]
		delete(rw.Rewrite, s)
		if lit, res := called(e); lit != nil && assignable(lit, res, nil) == "" && types.Identical(res, around(s).Results().At(0).Type()) {
			tail(lit.Body.List, x)
			done[s] = true
			rw.Rewrite[s] = func() string { return "{\n" + stmts(lit.Body.List, x) + "\n}" }
			return
		}
		done[s] = true
		rw.Rewrite[s] = func() string { return x + " = " + rw.Render(e) }
	case *ast.BlockStmt:
		nested(s, x)
	case *ast.IfStmt:
		nested(s.Body, x)
		tail([]ast.Stmt{s.Else}, x)
	case *ast.SwitchStmt:
		for _, c := range s.Body.List {
			clause(c.(*ast.CaseClause), x)
		}
	case *ast.TypeSwitchStmt:
		for _, c := range s.Body.List {
			clause(c.(*ast.CaseClause), x)
		}
	}
}

// nested is tail for a block that is rendered with the statement around it: where an if has taken
// in the statements after it, the block is rendered without them.
func nested(b *ast.BlockStmt, x string) {
	tail(b.List, x)
	if takesIn(b.List) {
		rw.Rewrite[b] = func() string { return "{\n" + stmts(b.List, x) + "\n}" }
	}
}

// clause is nested for the body of a case.
func clause(c *ast.CaseClause, x string) {
	tail(c.Body, x)
	if takesIn(c.Body) {
		rw.Rewrite[c] = func() string {
			if c.List == nil {
				return "default:\n" + stmts(c.Body, x)
			}
			es := []string{}
			for _, e := range c.List {
				es = append(es, rw.Render(e))
			}
			return "case " + strings.Join(es, ", ") + ":\n" + stmts(c.Body, x)
		}
	}
}

// takesIn: an if of l takes in the statements after it.
func takesIn(l []ast.Stmt) bool {
	for _, s := range l[:len(l)-1] {
		if f, ok := s.(*ast.IfStmt); ok && f.Else == nil {
			if _, ok := count(f.Body.List); ok {
				return true
			}
		}
	}
	return false
}

// done: returns that have become assignments (a return the walk meets again inside is no return).
var done = map[*ast.ReturnStmt]bool{}

// stmts renders a statement list whose ifs may have taken in the statements after them.
func stmts(l []ast.Stmt, x string) string {
	var b strings.Builder
	for i, s := range l {
		b.WriteString(rw.Render(s))
		if f, ok := s.(*ast.IfStmt); ok && f.Else == nil && i < len(l)-1 {
			if _, ok := count(f.Body.List); ok {
				break // the rest is in its else
			}
		}
		if i < len(l)-1 {
			b.WriteString("\n")
		}
	}
	return b.String()
}

// block is stmts, in a block of its own when l declares a name.
func block(l []ast.Stmt, x string) string {
	for _, s := range l {
		a, def := s.(*ast.AssignStmt)
		if _, ok := s.(*ast.DeclStmt); ok || def && a.Tok == token.DEFINE {
			return "{\n" + stmts(l, x) + "\n}"
		}
	}
	return stmts(l, x)
}

// body is the statement list of b where the return s stood.
func body(s *ast.ReturnStmt, b *ast.BlockStmt) string {
	declares, clash := false, false
	name := func(e ast.Expr) {
		declares = true
		if id, ok := e.(*ast.Ident); ok {
			clash = clash || param(s, id.Name)
		}
	}
	for _, x := range b.List {
		switch x := x.(type) {
		case *ast.DeclStmt:
			for _, sp := range x.Decl.(*ast.GenDecl).Specs {
				declares = true
				if v, ok := sp.(*ast.ValueSpec); ok {
					for _, n := range v.Names {
						name(n)
					}
				}
			}
		case *ast.AssignStmt:
			if x.Tok == token.DEFINE {
				for _, l := range x.Lhs {
					name(l)
				}
			}
		}
	}
	inner := rw.Render(b)
	if declares {
		if p, ok := rw.Parent[s].(*ast.BlockStmt); !ok || len(p.List) != 1 || clash {
			return inner
		}
	}
	return strings.TrimSpace(inner[1 : len(inner)-1])
}

// around is the signature of the function that n is in.
func around(n ast.Node) *types.Signature {
	for p := rw.Parent[n]; p != nil; p = rw.Parent[p] {
		switch p := p.(type) {
		case *ast.FuncLit:
			return rw.Info.TypeOf(p).(*types.Signature)
		case *ast.FuncDecl:
			return rw.Info.Defs[p.Name].Type().(*types.Signature)
		}
	}
	return nil
}

// param: the function that n is in has a parameter or receiver of that name (its body is the
// same scope).
func param(n ast.Node, name string) bool {
	for p := rw.Parent[n]; p != nil; p = rw.Parent[p] {
		var ls []*ast.FieldList
		switch p := p.(type) {
		case *ast.FuncLit:
			ls = []*ast.FieldList{p.Type.Params}
		case *ast.FuncDecl:
			ls = []*ast.FieldList{p.Type.Params, p.Recv}
		default:
			continue
		}
		for _, l := range ls {
			if l == nil {
				continue
			}
			for _, f := range l.List {
				for _, x := range f.Names {
					if x.Name == name {
						return true
					}
				}
			}
		}
		return false
	}
	return false
}
