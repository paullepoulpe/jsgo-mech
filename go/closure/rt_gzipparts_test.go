package closure

import (
	"bytes"
	"testing"
)

// TestGzipParts: a message written into the compressor in pieces, behind a head, compresses to the
// bytes that one array of head and message does.
func TestGzipParts(t *testing.T) {
	data := make([]int8, 300000)
	for i := range data {
		data[i] = int8(i * i >> 7 % 61)
	}
	ast := TypedAst_newBuilder()
	for _, n := range []int{0, 1, 5000, 32767, 32768, 65536, 200, 299999, 7} {
		ast.addCodeAst(LazyAst_newBuilder().setScript(ByteString_copyFrom(data[:n])).buildLastT_())
	}
	list := TypedAst_List_newBuilder().addTypedAsts(ast.buildLastT_()).buildLastT_()
	for _, n := range []int{0, 1, 5000, 65535, 300000} {
		got := ioGzipParts_(data[:n], &list.pbData_)
		want := append(append([]int8(nil), data[:n]...), list.toByteArray()...)
		if !bytes.Equal(u8_(got), u8_(Io_gzip(want))) {
			t.Fatalf("head of %d: other bytes", n)
		}
		if back := Io_gunzip(got).get(); !bytes.Equal(u8_(back), u8_(want)) {
			t.Fatal("not the data")
		}
	}
}
