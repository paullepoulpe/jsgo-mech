package closure

import (
	"hash/maphash"
	"reflect"
	"unsafe"
)

// The index of a typed map whose keys are compared by ==: the open-addressed table of positions that maps keyed by equals have (tmapExt_.slots: the hash
// in the high 32 bits, 1 + the position in the low ones). The keys are in TMap.keys already, so
// the index holds no key: a lookup reads one word of the table and compares one key.

const (
	fastAny_ = 1 + iota // any other type (an interface, a struct, a small number)
	fastStr_
	fast32_
	fast64_
)

var fastSeed_ = maphash.MakeSeed()

// fastKind_ is how the keys of type K are hashed.
func fastKind_[K comparable]() uint8 {
	switch t := reflect.TypeFor[K](); t.Kind() {
	case reflect.String:
		return fastStr_
	case reflect.Int32, reflect.Uint32:
		return fast32_
	case reflect.Pointer: // objects do not move: the address is the identity
		return fast64_
	}
	return fastAny_
}

// fastHash_ is the hash of *k, a key of kind hk.
func fastHash_[K comparable](hk uint8, k *K) uint32 {
	switch hk {
	case fastStr_:
		return strHash_(*(*string)(unsafe.Pointer(k)))
	case fast32_:
		return uint32(uint64(*(*uint32)(unsafe.Pointer(k))) * 0x9E3779B97F4A7C15 >> 32)
	case fastAny_:
		return uint32(maphash.Comparable(fastSeed_, *k))
	default:
		return uint32(*(*uint64)(unsafe.Pointer(k)) >> 3 * 0x9E3779B97F4A7C15 >> 32)
	}
}

// strHashes_ remembers the hashes of the strings hashed lately by the address and length of their
// bytes, as strIdCache_ does their ids: a name is looked up in one scope after another, and read
// from a map just before it is put there. An entry holds the bytes alive.
var strHashes_ [2048]struct {
	p *byte
	n int32
	h uint32
}

// strSlot_ is the place in a table of n entries (a power of two) for a string known by its address.
func strSlot_(s string, n int) int {
	return int((uintptr(unsafe.Pointer(unsafe.StringData(s)))>>3 ^ uintptr(len(s))) & uintptr(n-1))
}

func strHash_(s string) uint32 {
	if len(s) == 0 {
		return 0 // an empty string may have any address
	}
	p := unsafe.StringData(s)
	e := &strHashes_[(uintptr(unsafe.Pointer(p))>>3^uintptr(len(s)))&uintptr(len(strHashes_)-1)]
	if e.p == p && int(e.n) == len(s) {
		return e.h
	}
	h := uint32(maphash.String(fastSeed_, s))
	if len(s) < 1<<31 {
		e.p, e.n, e.h = p, int32(len(s)), h
	}
	return h
}

// findF is find through that index. A removed key keeps its slot until the index is rebuilt; its
// position is dead.
func (m *TMap[K, V]) findF(k K) int32 {
	x := m.x
	hv := fastHash_(x.hk, &k)
	mask := uint32(len(x.slots) - 1)
	for j := hv & mask; ; j = (j + 1) & mask {
		sl := x.slots[j&uint32(len(x.slots)-1)]
		if sl == 0 {
			return -1
		}
		if uint32(sl>>32) == hv {
			if i := int32(uint32(sl)) - 1; m.keys[i] == k && !m.isDead(int(i)) {
				return i
			}
		}
	}
}

// growF makes the index larger for the keys it has and the one just appended: the old index has
// the hashes.
func (m *TMap[K, V]) growF() {
	x := m.x
	old := x.slots
	x.slots = make([]uint64, 2*len(old))
	for _, sl := range old {
		if sl != 0 {
			if i := int32(uint32(sl)) - 1; !m.isDead(int(i)) {
				m.placeH(uint32(sl>>32), i)
			}
		}
	}
	n := len(m.keys) - 1
	m.placeH(fastHash_(x.hk, &m.keys[n]), int32(n))
}
