package closure

import (
	"fmt"
	"math/rand"
	"testing"
)

// checkFast_ runs random operations on a typed map with the flat index beside a Go map and a
// list of the keys in insertion order, and compares lookups, returned values and iteration.
func checkFast_[K comparable](t *testing.T, name string, key func(i int) K) {
	t.Helper()
	pool := make([]K, 3000)
	for i := range pool {
		pool[i] = key(i)
	}
	kc := &tconv_[K]{box: func(k K) any { return k }, unbox: func(v any) K { return v.(K) }}
	vc := &tconv_[int32]{box: func(v int32) any { return v }, unbox: func(v any) int32 { return v.(int32) }}
	for round := 0; round < 40; round++ {
		r := rand.New(rand.NewSource(int64(round)))
		m, want, order := newTMap_(kc, vc), map[K]int32{}, []K{}
		n := 1 + r.Intn(len(pool)) // how many keys the round uses: small maps have no index
		if round%3 == 0 {
			n = 1 + r.Intn(24)
		}
		dels := 1 + r.Intn(4)
		for op := 0; op < 6000; op++ {
			k, v := pool[r.Intn(n)], int32(r.Int31())
			old, had := want[k]
			switch x := r.Intn(10); {
			case x < dels:
				if got := m.Delete(k); had && got != old {
					t.Fatalf("%s: Delete(%v) = %d, want %d", name, k, got, old)
				}
				if had {
					delete(want, k)
					for i, o := range order {
						if o == k {
							order = append(order[:i:i], order[i+1:]...)
							break
						}
					}
				}
			case x < 9:
				if got := m.Put(k, v); had && got != old {
					t.Fatalf("%s: Put(%v) = %d, want %d", name, k, got, old)
				}
				if want[k] = v; !had {
					order = append(order, k)
				}
			case r.Intn(400) == 0:
				m.Clear()
				clear(want)
				order = nil
			}
			q := pool[r.Intn(n)]
			if w, ok := want[q]; m.Has(q) != ok || ok && m.Get(q) != w || m.Len() != int32(len(want)) {
				t.Fatalf("%s: round %d op %d: Has(%v) = %v, want %v; Len %d, want %d", name, round, op, q, m.Has(q), ok, m.Len(), len(want))
			}
		}
		i := 0
		for e := m.each(); e.next(); i++ {
			if i >= len(order) || e.k != order[i] || e.v != want[order[i]] {
				t.Fatalf("%s: entry %d of the iteration is %v", name, i, e.k)
			}
		}
		if i != len(order) {
			t.Fatalf("%s: %d entries, want %d", name, i, len(order))
		}
	}
}

func TestTMapFlatIndex(t *testing.T) {
	type pair struct{ a, b int32 }
	checkFast_(t, "string", func(i int) string { return fmt.Sprint("k", i) })
	checkFast_(t, "uint32", func(i int) uint32 { return uint32(i) << (i % 5) * 7 })
	checkFast_(t, "pointer", func(i int) *pair { return &pair{int32(i), 0} })
	checkFast_(t, "struct", func(i int) pair { return pair{int32(i % 50), int32(i / 50)} })
	checkFast_(t, "interface", func(i int) any {
		if i%2 == 0 {
			return i
		}
		return fmt.Sprint(i)
	})
	checkFast_(t, "bool", func(i int) bool { return i%2 == 0 })
}

// Objects of a slab are distinct, zeroed and stay as they are when later ones are made.
func TestSlab(t *testing.T) {
	type item struct {
		n int
		p *int
	}
	var s slab_[item]
	var all []*item
	seen := map[*item]bool{}
	for i := 0; i < 500; i++ {
		x := s.next()
		if *x != (item{}) || seen[x] {
			t.Fatalf("object %d is not a new one", i)
		}
		seen[x] = true
		x.n = i
		all = append(all, x)
	}
	for i, x := range all {
		if x.n != i {
			t.Fatalf("object %d holds %d", i, x.n)
		}
	}
}

// Lists and builders whose first array is made with them: growing past it copies, and two of
// them share nothing.
func TestSmallTogether(t *testing.T) {
	c := &tconv_[int32]{box: func(v int32) any { return v }, unbox: func(v any) int32 { return v.(int32) }}
	for n := int32(0); n <= 6; n++ {
		a, b := newTListN_(c, n), newTListN_(c, n)
		for i := int32(0); i < 9; i++ {
			a.add(i)
			b.add(-i)
		}
		for i := int32(0); i < 9; i++ {
			if a.get(i) != i || b.get(i) != -i {
				t.Fatalf("capacity %d: element %d is %d and %d", n, i, a.get(i), b.get(i))
			}
		}
	}
}
