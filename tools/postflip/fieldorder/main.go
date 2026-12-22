// Command fieldorder is a post-flip step: the fields of a class stand in the order that wastes no
// room between them. Java has no layout, so the translation keeps the order of the source, and a
// bool or an enum (one byte) between two references takes eight.
//
//	type X struct {              type X struct {
//		Base                         Base
//		kind_ X_Kind       ->        name string
//		name  string                 kind_ X_Kind
//		done  bool                   done  bool
//	}                            }
//
// Embedded fields stay first, in their order (a class starts with its superclass, on which the
// runtime relies). The others go by alignment, largest first; of those of one alignment the ones
// that hold references first (the collector reads an object up to its last reference); else they
// keep their order. A struct is changed only when that makes it smaller.
//
// Proof obligations, checked here: no composite literal of the struct lists values without field
// names (the only code whose meaning depends on the order, besides unsafe, which the generated
// files do not use on these). A struct with type parameters is left as it is, for its sizes are
// not known, and so is one with a comment that belongs to no field.
//
// usage: fieldorder [-n] <dir of package closure>
package main

import (
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"go/types"
	"os"
	"path/filepath"
	"sort"
	"strings"

	"postflip/rw"
)

func main() {
	rw.Load(os.Args[len(os.Args)-1])
	sizes := types.SizesFor("gc", "amd64")
	positional := map[types.Object]bool{}
	for _, f := range rw.Files {
		ast.Inspect(f, func(n ast.Node) bool {
			if cl, ok := n.(*ast.CompositeLit); ok && len(cl.Elts) > 0 {
				if _, keyed := cl.Elts[0].(*ast.KeyValueExpr); !keyed {
					t := rw.Info.TypeOf(cl)
					if p, ok := t.(*types.Pointer); ok {
						t = p.Elem()
					}
					if nt, ok := types.Unalias(t).(*types.Named); ok {
						positional[nt.Obj()] = true
					}
				}
			}
			return true
		})
	}
	type change struct {
		name     string
		old, new int64
	}
	var changes []change
	skipped := 0
	for _, f := range rw.Files {
		if !strings.HasPrefix(filepath.Base(rw.Fset.Position(f.Pos()).Filename), "g_") {
			continue
		}
		comments := readComments(rw.Fset.Position(f.Pos()).Filename)
		for _, d := range f.Decls {
			gd, ok := d.(*ast.GenDecl)
			if !ok {
				continue
			}
			for _, s := range gd.Specs {
				ts, ok := s.(*ast.TypeSpec)
				if !ok || ts.TypeParams != nil {
					continue
				}
				st, ok := ts.Type.(*ast.StructType)
				if !ok {
					continue
				}
				obj := rw.Info.Defs[ts.Name]
				old := sizes.Sizeof(obj.Type())
				fields := order(st, sizes)
				var vars []*types.Var
				for _, x := range fields {
					vars = append(vars, x.vars...)
				}
				size := sizes.Sizeof(types.NewStruct(vars, nil))
				if size >= old {
					continue
				}
				if positional[obj] || comments[ts.Name.Name] == nil {
					skipped++
					continue
				}
				changes = append(changes, change{ts.Name.Name, old, size})
				rw.Rewrite[st] = func() string {
					var b strings.Builder
					b.WriteString("struct {\n")
					for _, x := range fields {
						b.WriteString("\t" + strings.Replace(comments[ts.Name.Name][x.n], "\x00", rw.Render(x.f), 1) + "\n")
					}
					b.WriteString("}")
					return b.String()
				}
			}
		}
	}
	sort.SliceStable(changes, func(i, j int) bool { return changes[i].name < changes[j].name })
	var bytes int64
	for _, c := range changes {
		bytes += c.old - c.new
		if os.Args[1] == "-n" || len(changes) < 20 {
			fmt.Fprintf(os.Stderr, "%s: %d to %d bytes\n", c.name, c.old, c.new)
		}
	}
	fmt.Fprintf(os.Stderr, "fieldorder: %d structs smaller, by %d bytes on average; %d left for a literal or a comment\n", len(changes), bytes/int64(max(1, len(changes))), skipped)
	if os.Args[1] == "-n" {
		return
	}
	fmt.Fprintf(os.Stderr, "fieldorder: files changed: %d\n", rw.SaveChecked())
}

type field struct {
	f    *ast.Field
	n    int // its place in the source
	vars []*types.Var
	key  [2]int64 // by alignment, then those with references first
}

func order(st *ast.StructType, sizes types.Sizes) []field {
	var embedded, rest []field
	t := rw.Info.TypeOf(st).(*types.Struct)
	i := 0
	for n, f := range st.Fields.List {
		x := field{f: f, n: n}
		for n := max(1, len(f.Names)); n > 0; n-- {
			x.vars = append(x.vars, t.Field(i))
			i++
		}
		if len(f.Names) == 0 {
			embedded = append(embedded, x)
			continue
		}
		x.key[0] = -sizes.Alignof(x.vars[0].Type())
		if !references(x.vars[0].Type()) {
			x.key[1] = 1
		}
		rest = append(rest, x)
	}
	sort.SliceStable(rest, func(i, j int) bool {
		a, b := rest[i].key, rest[j].key
		return a[0] < b[0] || a[0] == b[0] && a[1] < b[1]
	})
	return append(embedded, rest...)
}

// references reports whether a value of type t holds a pointer.
func references(t types.Type) bool {
	switch u := t.Underlying().(type) {
	case *types.Basic:
		return u.Info()&types.IsString != 0 || u.Kind() == types.UnsafePointer
	case *types.Array:
		return u.Len() > 0 && references(u.Elem())
	case *types.Struct:
		for i := 0; i < u.NumFields(); i++ {
			if references(u.Field(i).Type()) {
				return true
			}
		}
		return false
	}
	return true
}

// readComments gives, for each struct of a file, its fields' comments around a \x00 for the field; a
// struct with a comment that belongs to no field is left out.
func readComments(name string) map[string][]string {
	fset, src := token.NewFileSet(), rw.Src[rw.Fset.File(fileOf(name).Pos())]
	f, err := parser.ParseFile(fset, name, src, parser.ParseComments)
	if err != nil {
		panic(err)
	}
	text := func(n ast.Node) string { return string(src[fset.Position(n.Pos()).Offset:fset.Position(n.End()).Offset]) }
	out := map[string][]string{}
	ast.Inspect(f, func(n ast.Node) bool {
		ts, ok := n.(*ast.TypeSpec)
		if !ok {
			return true
		}
		st, ok := ts.Type.(*ast.StructType)
		if !ok {
			return true
		}
		own := map[*ast.CommentGroup]bool{}
		fields := []string{}
		for _, x := range st.Fields.List {
			s := "\x00"
			if x.Doc != nil {
				own[x.Doc] = true
				s = text(x.Doc) + "\n\t" + s
			}
			if x.Comment != nil {
				own[x.Comment] = true
				s += " " + text(x.Comment)
			}
			fields = append(fields, s)
		}
		for _, c := range f.Comments {
			if c.Pos() > st.Pos() && c.End() < st.End() && !own[c] && !inside(st, c) {
				return true
			}
		}
		out[ts.Name.Name] = fields
		return true
	})
	return out
}

// inside reports whether c is within a field, whose text keeps it.
func inside(st *ast.StructType, c *ast.CommentGroup) bool {
	for _, x := range st.Fields.List {
		if c.Pos() > x.Pos() && c.End() < x.End() {
			return true
		}
	}
	return false
}

func fileOf(name string) *ast.File {
	for _, f := range rw.Files {
		if rw.Fset.Position(f.Pos()).Filename == name {
			return f
		}
	}
	return nil
}
