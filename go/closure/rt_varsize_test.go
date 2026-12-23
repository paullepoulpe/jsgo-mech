package closure

import (
	"testing"
	"unsafe"
)

// TestVarSizes: what the passes of the optimizations make by the million stays small.
func TestVarSizes(t *testing.T) {
	for _, s := range []struct {
		name      string
		size, max uintptr
	}{
		{"Var", unsafe.Sizeof(Var{}), 48}, {"TypedVar", unsafe.Sizeof(TypedVar{}), 48}, {"Scope", unsafe.Sizeof(Scope{}), 40},
		{"Reference", unsafe.Sizeof(Reference{}), 32}, {"ReferenceCollection", unsafe.Sizeof(ReferenceCollection{}), 56},
	} {
		if s.size > s.max {
			t.Errorf("%s has %d bytes, want at most %d", s.name, s.size, s.max)
		}
	}
}

func TestScopeDepth(t *testing.T) {
	var s AbstractScope
	for _, d := range []int32{0, 1, 65535, 65536, 1<<24 - 1} {
		if s.class_ = 2; true {
			s.setDepth_(d)
		}
		if s.depth_() != d || s.class_ != 2 {
			t.Errorf("depth %d: got %d, class %d", d, s.depth_(), s.class_)
		}
	}
}

func TestVarFlags(t *testing.T) {
	var f varFlags_
	f.set(markedEscaped_, true)
	f.set(typeInferred_, true)
	f.set(markedEscaped_, false)
	if f.has(markedEscaped_) || !f.has(typeInferred_) || f.has(markedAssignedExactlyOnce_) {
		t.Errorf("flags %b", f)
	}
}
