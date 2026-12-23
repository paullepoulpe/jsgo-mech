package closure

import (
	"math/rand"
	"slices"
	"testing"
)

// TestPresize compares maps made at a size, too small and too large ones, with a map that grows.
func TestPresize(t *testing.T) {
	tc_int32 := &tconv_[int32]{box: func(v int32) any { return v }, unbox: func(v any) int32 { return v.(int32) }}
	random := rand.New(rand.NewSource(1))
	for _, room := range []int32{0, 63, 64, 100, 5000} {
		made, grown := newTMap_(tc_string, tc_int32), newTMap_(tc_string, tc_int32)
		made.presize_(room)
		scope := Scope_createGlobalScope(new_Node_Token(Token_rhino_ROOT))
		var vars []*Var
		for i := 0; i < 400; i++ {
			vars = append(vars, scope.declare("v"+istr_(int64(i)), IR_name("v"), nil))
		}
		madeV, grownV := newTMap_(tch_p_Var, tc_int32), newTMap_(tch_p_Var, tc_int32)
		madeV.presize_(room)
		for i := int32(0); i < 3000; i++ {
			k, v := "k"+istr_(int64(random.Intn(1000))), vars[random.Intn(len(vars))]
			if random.Intn(4) == 0 {
				made.Delete(k)
				grown.Delete(k)
				madeV.Delete(v)
				grownV.Delete(v)
				continue
			}
			made.Put(k, i)
			grown.Put(k, i)
			madeV.Put(v, i)
			grownV.Put(v, i)
		}
		list := func(m *TMap[string, int32]) (l []string) {
			for k, v := range m.All() {
				l = append(l, k+"="+istr_(int64(v)))
			}
			return l
		}
		if a, b := list(made), list(grown); !slices.Equal(a, b) {
			t.Errorf("room %d: the maps of strings differ: %v, want %v", room, a, b)
		}
		if madeV.Len() != grownV.Len() {
			t.Errorf("room %d: %d variables, want %d", room, madeV.Len(), grownV.Len())
		}
		for _, v := range vars {
			if madeV.Has(v) != grownV.Has(v) || madeV.Get(v) != grownV.Get(v) {
				t.Errorf("room %d: %s differs", room, v.getName())
			}
		}
	}
}
