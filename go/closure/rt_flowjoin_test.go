package closure

import (
	"math/rand"
	"testing"
)

func TestHamtPMapReconcile(t *testing.T) {
	random := rand.New(rand.NewSource(42))
	empty := HamtPMap_empty[string, string]()
	str := func(i int) string { return "s" + istr_(int64(i)) }
	of := func(m map[string]string, k string) string { // null for an absent key
		if v, ok := m[k]; ok {
			return v
		}
		return nullstr_
	}
	for round := 0; round < 3000; round++ {
		span := 1 + random.Intn(200)
		a, b := map[string]string{}, map[string]string{}
		left, right := empty, empty
		for i := random.Intn(30); i > 0; i-- {
			k := str(random.Intn(span))
			a[k], left = str(i), left.plus_Object_Object(k, str(i))
		}
		if random.Intn(2) == 0 { // the right map often shares most of the left one
			right = left
			for k, v := range a {
				b[k] = v
			}
		}
		for i := random.Intn(8); i > 0; i-- {
			k := str(random.Intn(span))
			b[k], right = str(i), right.plus_Object_Object(k, str(i))
		}
		kind := random.Intn(3)
		join := func(k, x, y string) string {
			switch {
			case x == nullstr_ && kind == 0:
				return y + "+"
			case x == nullstr_:
				return y
			case y == nullstr_ || kind == 1:
				return x
			}
			return max(x, y)
		}
		want := map[string]string{}
		for _, m := range []map[string]string{a, b} {
			for k := range m {
				if want[k] = of(a, k); of(a, k) != of(b, k) {
					want[k] = join(k, of(a, k), of(b, k))
				}
			}
		}
		joined := left.reconcile_PMap_Reconciler(right, PMap_Reconciler[string, string](join))
		joined.assertCorrectStructure()
		n := 0
		joined.walk_(func(k, v string) {
			if n++; want[k] != v {
				t.Fatalf("round %d: %s is %s, want %s", round, k, v, want[k])
			}
		})
		if n != len(want) {
			t.Fatalf("round %d: %d keys, want %d", round, n, len(want))
		}
		for k, v := range a {
			if left.get(k) != v {
				t.Fatal("the left map changed")
			}
		}
		for k, v := range b {
			if right.get(k) != v {
				t.Fatal("the right map changed")
			}
		}
		if len(a) > 0 && left.reconcile_PMap_Reconciler(empty, func(k, x, y string) string { return x }) != left {
			t.Fatal("a map joined with the empty one was copied")
		}
	}
}

func (this *HamtPMap[K, V]) walk_(f func(K, V)) {
	if !this.isEmpty() {
		f(this.key_, this.value_)
	}
	for _, c := range this.children() {
		c.walk_(f)
	}
}

func TestScopePool(t *testing.T) {
	root := Scope_createGlobalScope(new_Node_Token(Token_rhino_ROOT))
	parent := root
	for i := 0; i < 100; i++ {
		s := Scope_createChildScope(parent, new_Node_Token(Token_rhino_FOR))
		if s.poolOf_() != root.poolOf_() || s.getDepth() != int32(i+1) || s.getVarCount() != 0 || s.getParent_rScope() != parent {
			t.Fatalf("scope %d is not as new", i)
		}
		for j := 0; j < 7; j++ {
			name := "v" + istr_(int64(j))
			v := s.declare(name, IR_name(name), nil)
			if v.getName() != name || v.scope_ != s || s.getOwnSlot_String_rAbstractVar_rVar(name) != v || s.getVarCount() != int32(j+1) {
				t.Fatalf("variable %d of scope %d", j, i)
			}
		}
		parent = s
	}
}
