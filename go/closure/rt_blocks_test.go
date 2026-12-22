package closure

import (
	"strings"
	"testing"
	"unsafe"
)

// Arrays from one block never share an element, also when one outgrows its place.
func TestPtrBlock(t *testing.T) {
	var b ptrBlock_
	x := new(int)
	all := [][]unsafe.Pointer{}
	for i := 0; i < 400; i++ {
		s := b.take(2 + i%15)
		if len(s) != cap(s) {
			t.Fatal("room beyond the end")
		}
		for _, p := range s {
			if p != nil {
				t.Fatal("not empty")
			}
		}
		for k := range s {
			s[k] = unsafe.Pointer(x)
		}
		all = append(all, append(s, nil))
	}
	for i, s := range all {
		if len(s) != 3+i%15 || s[len(s)-1] != nil || s[len(s)-2] != unsafe.Pointer(x) {
			t.Fatal("overwritten", i)
		}
	}
}

// A key made again for the same bytes is the same; one for other bytes is equal, and hashes alike.
func TestStringKeyReuse(t *testing.T) {
	s := strings.Repeat("ab", 20)
	k := new_Property_StringKey(s)
	if new_Property_StringKey(s) != k {
		t.Error("not reused")
	}
	if p := new_Property_StringKey(s[:10]); p == k || p.string() != s[:10] {
		t.Error("prefix confused with the string")
	}
	c := new_Property_StringKey(strings.Clone(s))
	if !c.equals(k) || c.hashCode() != k.hashCode() {
		t.Error("equal keys differ")
	}
	if new_Property_StringKey("").string() != "" {
		t.Error("empty")
	}
}
