package closure

import "unsafe"

// strBlocks_ makes strings that live equally long: their bytes are cut from blocks (post-flip).
type strBlocks_ struct{ b []byte }

func (r *strBlocks_) ofCodePoints(cps []int32) string {
	if len(cps) == 0 {
		return ""
	}
	if need := 4 * len(cps); cap(r.b)-len(r.b) < need {
		if need > 1024 {
			return new_String_intArr_int_int(cps, 0, int32(len(cps)))
		}
		r.b = make([]byte, 0, 16384)
	}
	at := len(r.b)
	for _, cp := range cps {
		r.b = appendCP_(r.b, cp)
	}
	return unsafe.String(&r.b[at], len(r.b)-at)
}

// of is string(b).
func (r *strBlocks_) of(b []byte) string {
	if len(b) == 0 {
		return ""
	}
	if cap(r.b)-len(r.b) < len(b) {
		if len(b) > 1024 {
			return string(b)
		}
		r.b = make([]byte, 0, 16384)
	}
	at := len(r.b)
	r.b = append(r.b, b...)
	return unsafe.String(&r.b[at], len(b))
}
