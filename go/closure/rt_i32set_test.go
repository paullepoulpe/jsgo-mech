package closure

import (
	"math/rand"
	"slices"
	"testing"
)

func TestI32set(t *testing.T) {
	var s i32set_
	r := rand.New(rand.NewSource(1))
	for round := 0; round < 200; round++ {
		var want []int32
		for i := r.Intn(80); i > 0; i-- {
			v := int32(r.Intn(50))
			if s.add(v); !slices.Contains(want, v) {
				want = append(want, v)
			}
		}
		if got := s.take(); !slices.Equal(got, want) {
			t.Fatalf("round %d: %v, want %v", round, got, want)
		}
	}
}
