package closure

import (
	"hash/maphash"
	"unsafe"
)

// The compiler makes the same short strings again and again: the qualified name of a node each
// time a pass asks for it, the words of comments. Their bytes are put together in strRoom_, and
// sameStr_ makes a string of them only when it has not made one for the same bytes lately. (One
// thread runs the compiler: no lock.)
var (
	strRoom_    []byte
	recentStrs_ [32768]string
	sameBlocks_ strBlocks_
	joinRoom_   []byte // the builder of the last QualifiedName.join
)

// strRoomOf_ is strRoom_ with n bytes, whose content is anything.
func strRoomOf_(n int) []byte {
	if cap(strRoom_) < n {
		strRoom_ = make([]byte, max(n, 256))
	}
	return strRoom_[:n]
}

// sameStr_ is string(b).
func sameStr_(b []byte) string {
	if len(b) == 0 || len(b) > 128 {
		return string(b)
	}
	e := &recentStrs_[maphash.Bytes(fastSeed_, b)&uint64(len(recentStrs_)-1)]
	if *e != unsafe.String(&b[0], len(b)) {
		*e = sameBlocks_.of(b)
	}
	return *e
}

// joinStr_ is a + sep + b.
func joinStr_(a, sep, b string) string {
	r := strRoomOf_(len(a) + len(sep) + len(b))
	n := copy(r, a)
	n += copy(r[n:], sep)
	copy(r[n:], b)
	return sameStr_(r)
}
