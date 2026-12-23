package closure

import (
	"math/rand"
	"slices"
	"testing"
	"unsafe"
)

func TestScopeSize(t *testing.T) {
	if s, v, w := unsafe.Sizeof(Scope{}), unsafe.Sizeof(Var{}), unsafe.Sizeof(TypedVar{}); s != 40 || v != 48 || w != 48 {
		t.Errorf("a Scope has %d bytes, a Var %d, a TypedVar %d, want 40, 48 and 48", s, v, w)
	}
}

// TestScopeVars declares and undeclares variables and compares the scope with a list of the names.
func TestScopeVars(t *testing.T) {
	random := rand.New(rand.NewSource(1))
	for round := 0; round < 300; round++ {
		s := Scope_createGlobalScope(new_Node_Token(Token_rhino_ROOT))
		var want []string
		for i := 0; i < 60; i++ {
			name := "n" + istr_(int64(random.Intn(1+round%80)))
			if at := slices.Index(want, name); at < 0 {
				if s.hasOwnSlot(name) {
					t.Fatalf("%s is declared", name)
				}
				v := s.declare(name, IR_name(name), nil)
				if v.getIndex() != int32(len(want)) {
					t.Fatalf("%s has index %d, want %d", name, v.getIndex(), len(want))
				}
				want = append(want, name)
			} else if random.Intn(3) == 0 {
				s.undeclare(s.getOwnSlot_String_rAbstractVar_rVar(name))
				want = slices.Delete(want, at, at+1)
			}
			var got, erased []string
			for v := range elemsT_(s.getVarIterable_rIterableOf_Var()) {
				got = append(got, v.getName())
				if s.getVar_String_rVar(v.getName()) != v {
					t.Fatalf("%s is not found", v.getName())
				}
			}
			for it := s.getAllSymbols_rIterableOf_Var().iterator(); it.hasNext(); {
				erased = append(erased, it.next().(*Var).getName())
			}
			if !slices.Equal(got, want) || !slices.Equal(erased, want) || s.getVarCount() != int32(len(want)) {
				t.Fatalf("round %d: %v and %v, want %v", round, got, erased, want)
			}
		}
		if s.clearVarsInternal(); s.getVarCount() != 0 || s.hasOwnSlot("n0") {
			t.Fatal("the scope was not cleared")
		}
	}
}
