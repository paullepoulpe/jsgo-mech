package closure

import (
	"reflect"
	"testing"
)

// TestInPlaceCollections: initTList_, initTListN_, initTMap_, initTMapN_, initTSet_ and
// initTSetN_ (post-flip inlinefld) make, in a value that held anything before, the collection
// the constructor of the same name makes: the same fields and the same capacity of the list's
// slice; and a collection made in place behaves as one made by the constructor.
func TestInPlaceCollections(t *testing.T) {
	// newTSet_ and newTSetN_ make the same set, with room for a few keys: bareSet checks the room
	// and takes it away, for the comparison of everything else.
	bareSet := func(t *testing.T, s *TSet[string]) bool {
		ok := len(s.keys) == 0 && cap(s.keys) == 4
		if !ok {
			t.Errorf("a new set has %d keys, room for %d", len(s.keys), cap(s.keys))
		}
		s.keys = nil
		return ok
	}
	type holder struct {
		l TList[string]
		m TMap[string, int32]
		s TSet[string]
	}
	tc_int32 := &tconv_[int32]{box: func(v int32) any { return v }, unbox: func(v any) int32 { return v.(int32) }}
	var h holder
	h.l.items = []string{"x"}
	h.l.imm = true
	h.m.live = 3
	h.s.imm = true
	for _, n := range []int32{0, 1, 7} {
		initTListN_(&h.l, tc_string, n)
		if want := newTListN_(tc_string, n); !reflect.DeepEqual(h.l, *want) || cap(h.l.items) != cap(want.items) {
			t.Errorf("initTListN_(%d) = %+v, want %+v", n, h.l, *want)
		}
		initTMapN_(&h.m, tc_string, tc_int32, n)
		if want := newTMap_(tc_string, tc_int32); !reflect.DeepEqual(h.m, *want) {
			t.Errorf("initTMapN_(%d) = %+v, want %+v", n, h.m, *want)
		}
		// newTMapN_ makes the same map, for a few entries with the room for them
		m := newTMapN_(tc_string, tc_int32, n)
		if room := n > 0 && n <= 4; len(m.keys) != 0 || len(m.vals) != 0 || (m.keys != nil) != room || cap(m.keys) != cap(m.vals) {
			t.Errorf("newTMapN_(%d): room for %d, %d", n, cap(m.keys), cap(m.vals))
		}
		m.keys, m.vals = nil, nil
		if !reflect.DeepEqual(h.m, *m) {
			t.Errorf("newTMapN_(%d) = %+v, want %+v", n, *m, h.m)
		}
		initTSetN_(&h.s, tc_string, n)
		if want := newTSetN_(tc_string, n); !bareSet(t, want) || !reflect.DeepEqual(h.s, *want) {
			t.Errorf("initTSetN_(%d) = %+v, want %+v", n, h.s, *want)
		}
	}
	initTList_(&h.l, tc_string)
	initTMap_(&h.m, tc_string, tc_int32)
	initTSet_(&h.s, tc_string)
	set := newTSet_(tc_string)
	if !bareSet(t, set) || !reflect.DeepEqual(h.l, *newTList_(tc_string)) || !reflect.DeepEqual(h.m, *newTMap_(tc_string, tc_int32)) || !reflect.DeepEqual(h.s, *set) {
		t.Errorf("in place: %+v, %+v, %+v", h.l, h.m, h.s)
	}
	for i := 0; i < 20; i++ {
		h.l.add(istr_(int64(i)))
		h.m.Put(istr_(int64(i)), int32(i))
		h.s.Add(istr_(int64(i % 7)))
	}
	l := &h.l
	if l.size() != 20 || h.m.Len() != 20 || h.s.Len() != 7 || l.get(3) != "3" || h.m.Get("19") != 19 || !h.s.Has("6") {
		t.Errorf("in place: %d %d %d", l.size(), h.m.Len(), h.s.Len())
	}
	if l.asList() != l.asList() || List(l.asList()) == List(newTList_(tc_string).asList()) {
		t.Errorf("in place: the list's view has not the list's identity")
	}
}
