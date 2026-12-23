package closure

import (
	"math/rand"
	"testing"
)

// A map that is emptied starts again at the front; a work queue keeps its order.
func TestTMapEmptied(t *testing.T) {
	tc_int32 := &tconv_[int32]{box: func(v int32) any { return v }, unbox: func(v any) int32 { return v.(int32) }}
	rnd := rand.New(rand.NewSource(3))
	for round := 0; round < 200; round++ {
		m := newTMap_(tc_string, tc_string)
		h := newTMap_(tc_int32, tc_string) // compared through its hash or ==
		var order []string
		limit := 1 + rnd.Intn(40)
		for i := 0; i < 3000; i++ {
			k := string(rune('0' + rnd.Intn(limit)))
			if at := indexOfStr_(order, k); rnd.Intn(5) < 2 || len(order) >= limit/2+1 {
				if len(order) == 0 {
					continue
				}
				if rnd.Intn(2) == 0 {
					k, at = order[0], 0
				}
				if at < 0 {
					continue
				}
				if m.FirstKey() != order[0] || m.Delete(k) != k+"!" || h.Delete(int32(k[0])) != k+"!" {
					t.Fatal("wrong first key or value")
				}
				order = append(order[:at:at], order[at+1:]...)
			} else {
				m.Put(k, k+"!")
				h.Put(int32(k[0]), k+"!")
				if at < 0 {
					order = append(order, k)
				}
			}
			if int(m.Len()) != len(order) || int(h.Len()) != len(order) {
				t.Fatal("size")
			}
			j := 0
			for k := range m.Keys() {
				if k != order[j] {
					t.Fatal("order")
				}
				j++
			}
			for c := 0; c < limit; c++ {
				k := string(rune('0' + c))
				if m.Has(k) != (indexOfStr_(order, k) >= 0) || h.Has(int32(k[0])) != m.Has(k) {
					t.Fatal("membership of", k)
				}
			}
		}
	}
	for n := 1; n < 40; n++ { // all entries taken out through an iterator, after some went from the front
		s := newTSet_(tc_string)
		for i := 0; i < n; i++ {
			s.Add(string(rune('A' + i)))
		}
		for i := 0; i < n/3; i++ {
			s.Delete(s.FirstKey())
		}
		it, seen := s.cursor(), n/3
		for it.hasNext() {
			if it.nextKey() != string(rune('A'+seen)) {
				t.Fatal("iterator order")
			}
			it.remove()
			seen++
		}
		if seen != n || s.Len() != 0 {
			t.Fatal("iterator stopped at", seen, "of", n)
		}
		if s.Add("x"); s.FirstKey() != "x" || !s.Has("x") || s.Len() != 1 {
			t.Fatal("an emptied set does not take entries")
		}
	}
	q := newTMap_(tc_string, tc_string)
	for i := 0; i < 100; i++ {
		q.Put("a", "")
		q.Delete("a")
		q.Put("b", "")
		q.Put("c", "")
		q.Delete("b")
		q.Delete("c")
	}
	if len(q.keys) != 0 || cap(q.keys) > 8 {
		t.Fatal("an emptied queue grew to", cap(q.keys))
	}
}

func indexOfStr_(l []string, k string) int {
	for i, x := range l {
		if x == k {
			return i
		}
	}
	return -1
}
