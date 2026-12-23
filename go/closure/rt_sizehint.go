package closure

import "reflect"

// A pass that runs again finds about as much as it did the last time: its largest table is made at
// that size, so that it does not grow by doubling, a copy each time (post-flip).
var sizeHints_ = map[any]int32{}

// sizeHint_ says how large the table of a pass was the last time, for the use that key names.
func sizeHint_(key any) int32 { return sizeHints_[key] }

// keepSizeHint_ is called when the table of a pass is complete.
func keepSizeHint_(key any, n int32) { sizeHints_[key] = n }

// presize_ makes room in an empty map for n entries, and a few more, index included. Below 64
// entries it does nothing: those tables come from blocks.
func (m *TMap[K, V]) presize_(n int32) {
	if n < 64 || len(m.keys) != 0 || cap(m.keys) >= int(n) || m.imm || m.x != nil && m.x.sort != nil {
		return
	}
	n += n / 16
	m.keys, m.vals = make([]K, 0, n), make([]V, 0, n)
	x := m.ext()
	slots := 16
	for 3*slots < 4*int(n) {
		slots *= 2
	}
	x.slots = make([]uint64, slots)
	if m.kc.hash != nil {
		x.hs = make([]int32, 0, n)
	} else if x.hk == 0 {
		x.hk = fastKind_[K]()
	}
}

// typeKey_ is the class of v as the key of a size hint.
func typeKey_(v any) any { return reflect.TypeOf(v) }
