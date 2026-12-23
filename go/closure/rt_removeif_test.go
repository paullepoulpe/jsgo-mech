package closure

import "testing"

// TestRemoveIf: any part of the entries can go, and the order of the others stays.
func TestRemoveIf(t *testing.T) {
	tc_int32 := &tconv_[int32]{box: func(v int32) any { return v }, unbox: func(v any) int32 { return v.(int32) }}
	for _, n := range []int32{0, 1, 5, 9, 40, 300} {
		for _, mod := range []int32{1, 2, 3, 1000} {
			m := newTMap_(tc_int32, tc_int32)
			for i := int32(0); i < n; i++ {
				m.Put(i, i*2)
			}
			m.removeIf_(func(k, v int32) bool { return k%mod == 0 && v == 2*k })
			want := []int32{}
			for i := int32(0); i < n; i++ {
				if i%mod != 0 {
					want = append(want, i)
				}
			}
			i := 0
			for k, v := range m.All() {
				if i >= len(want) || k != want[i] || v != 2*k {
					t.Fatalf("n %d mod %d: entry %d is %d=%d, want %v", n, mod, i, k, v, want)
				}
				i++
			}
			if i != len(want) || int(m.Len()) != i {
				t.Fatalf("n %d mod %d: %d entries, Len %d, want %d", n, mod, i, m.Len(), len(want))
			}
		}
	}
}
