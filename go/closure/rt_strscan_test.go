package closure

import (
	"strings"
	"testing"
)

// TestLineScan: the searches for line terminators find what a look at every UTF-16 unit finds.
func TestLineScan(t *testing.T) {
	for _, s := range []string{"", "\n", "\r", "\r\n", "a\r\nb\rc\nd", "a\n\r\n\r", "\u2028x\u2029\r\n\u00e9\n", strings.Repeat("ab\r", 200) + "\nz", strings.Repeat("\u00e9b\r\n", 200)} {
		u := utf16Of_(s)
		want, ends := int32(0), []int32{}
		for i := int32(0); i < u.length(); i++ {
			if SourceFile_jscomp_isLineTerminator(u.charAt(i)) {
				ends = append(ends, i)
				if u.charAt(i) == '\r' && i+1 < u.length() && u.charAt(i+1) == '\n' {
					i++
				}
				want++
			}
		}
		if n := lineTerminators_(s); n != want {
			t.Errorf("%q: %d line terminators, want %d", s, n, want)
		}
		k := 0
		for i := int32(0); i < u.length(); i++ {
			if i = u.lineEnd_(i); i == u.length() {
				break
			}
			if SourceFile_jscomp_isLineTerminator(u.charAt(i)) {
				if k == len(ends) || ends[k] != i {
					t.Fatalf("%q: a line ends at %d, want %v", s, i, ends)
				}
				k++
				if u.charAt(i) == '\r' && i+1 < u.length() && u.charAt(i+1) == '\n' {
					i++
				}
			}
		}
		if k != len(ends) {
			t.Errorf("%q: %d lines end, want %d", s, k, len(ends))
		}
	}
}

// TestCompareUnits: utf16Compare_ is String.compareTo.
func TestCompareUnits(t *testing.T) {
	ss := []string{"", "a", "ab", "abcdefgh", "abcdefghi", "abcdefgx", "abcdefghijklmnopq", "abcdefghijklmnopr", "\u00e9", "abcdefg\u00e9", "abcdefg\u00ea", "\u00e9a", "\u00e9b", "\U0001F600", "\uffee", "abcdefg\U0001F600", "abcdefg\uffee", "z\U0001F600a", "z\U0001F601"}
	for _, a := range ss {
		for _, b := range ss {
			if x, y := utf16Compare_(a, b), utf16CompareUnits_(a, b); x != y {
				t.Errorf("%q %q: %d, want %d", a, b, x, y)
			}
		}
	}
}
