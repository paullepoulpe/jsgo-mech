package closure

import (
	"math/rand"
	"testing"
)

type tpqEl_ struct{ p, id int32 }

// A TPQueue gives its elements in the order of a PriorityQueue, equal ones included.
func TestTPQueueOrder(t *testing.T) {
	cmp := Comparator[*tpqEl_](func(a, b *tpqEl_) int32 { return a.p - b.p })
	r := rand.New(rand.NewSource(1))
	for round := 0; round < 300; round++ {
		q := newTPQueue_(cmp)
		old := newPriorityQueueT_(cmp, func(v any) *tpqEl_ { return v.(*tpqEl_) })
		for k := int32(0); k < 200; k++ {
			switch {
			case r.Intn(5) < 3:
				e := &tpqEl_{int32(r.Intn(12)), k}
				q.add_t(e)
				old.add(e)
			case r.Intn(40) == 0:
				q.clear()
				old.clear()
			default:
				want, _ := old.poll().(*tpqEl_)
				if got := q.poll_t(); got != want {
					t.Fatalf("round %d step %d: %v, want %v", round, k, got, want)
				}
			}
			if q.isEmpty() != old.isEmpty() {
				t.Fatal("isEmpty")
			}
		}
	}
}

func TestTPQueueThrows(t *testing.T) {
	q := newTPQueue_(Comparator[*tpqEl_](func(a, b *tpqEl_) int32 { return 0 }))
	for name, f := range map[string]func(){
		"add(null)":         func() { q.add_t(nil) },
		"remove() of empty": func() { q.remove_0_t() },
	} {
		func() {
			defer func() {
				if recover() == nil {
					t.Error(name + " does not throw")
				}
			}()
			f()
		}()
	}
	if q.poll_t() != nil {
		t.Error("poll() of empty")
	}
}
