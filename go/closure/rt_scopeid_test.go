package closure

import "testing"

// TestImplicitVarIds: the ids of the implicit variables' names give what AbstractScope_ImplicitVar_of gives the names.
func TestImplicitVarIds(t *testing.T) {
	for _, s := range []string{"", nullstr_, "arguments", "exports", "super", "this", "x", "argument"} {
		if a, b := implicitVarOf_(strId_(strid_(s))), AbstractScope_ImplicitVar_of(s); a != b {
			t.Errorf("%q: %d, want %d", s, a, b)
		}
	}
}

// TestStringPoolIds: a string keeps its first offset, and the pool has the strings in the order of their offsets.
func TestStringPoolIds(t *testing.T) {
	b := StringPool_builder()
	for i, s := range []string{"", "pool-a", "pool-b", "pool-a", "", "pool-\u00e9\U0001F600"} {
		if want := []int32{0, 1, 2, 1, 0, 3}[i]; b.put(s) != want {
			t.Errorf("%q is not at %d", s, want)
		}
	}
	p := b.build()
	if p.maxLength != 8 || p.get(1) != "pool-a" || p.get(3) != "pool-\u00e9\U0001F600" {
		t.Errorf("pool %v", p)
	}
}

// TestStringIds: strings keep their ids while the table grows, and two strings of one content have one id.
func TestStringIds(t *testing.T) {
	if strid_(nullstr_) != 0 || strid_("") != 1 || strid_str_(0) != nullstr_ {
		t.Error("ids of null and the empty string")
	}
	ids := map[uint32]string{}
	name := func(i int) string { return "grow" + istr_(int64(i)) }
	for i := 0; i < 40000; i++ {
		ids[strid_(name(i))] = name(i)
	}
	if len(ids) != 40000 {
		t.Errorf("%d ids", len(ids))
	}
	for i := 0; i < 40000; i++ {
		if id := strid_(name(i)); ids[id] != name(i) || strid_str_(id) != name(i) {
			t.Fatalf("%s has id %d of %s", name(i), id, ids[id])
		}
	}
}
