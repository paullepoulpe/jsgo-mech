package closure

import (
	"bytes"
	"testing"
)

// TestGzipParts: the parts compress to the bytes that one array of them all does.
func TestGzipParts(t *testing.T) {
	data := make([]int8, 300000)
	for i := range data {
		data[i] = int8(i * i >> 7 % 61)
	}
	want := Io_gzip(data)
	for _, n := range []int{0, 1, 5000, 65535, 65536, 299999, 300000} {
		got := ioGzipParts_(data[:n], data[n:])
		if !bytes.Equal(u8_(got), u8_(want)) {
			t.Fatalf("cut at %d: other bytes", n)
		}
	}
	if back := Io_gunzip(want).get(); !bytes.Equal(u8_(back), u8_(data)) {
		t.Fatal("not the data")
	}
}
