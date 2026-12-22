package closure

import "unsafe"

var tab_ []any
var bases_ []unsafe.Pointer

type htabPtr_ = unsafe.Pointer

func htabPtrOf_[X any](x *X) htabPtr_ { return unsafe.Pointer(x) }
func htabAs_[X any](c uint32) *X      { return (*X)(bases_[c>>1]) }
func htab_get_(c uint32) any          { return tab_[c>>1] }
func htab_set_(loc *uint32, v any, flag bool) {
	tab_ = append(tab_, v)
	*loc = uint32(len(tab_)-1) << 1
	if flag {
		*loc |= 1
	}
}
