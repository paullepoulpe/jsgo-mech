package closure

import (
	"bytes"
	"testing"
)

func TestAstNodeWriter(t *testing.T) {
	for _, size := range []int{0, 1, 125, 126, 127, 128, 129, 16380, 16383, 16384, 70000} {
		jsdoc := OptimizationJsdoc_newBuilder()
		for i := 0; i < size; i++ {
			jsdoc.addKind(JsdocTag_JSDOC_NO_INLINE)
		}
		doc := jsdoc.buildLastT_()
		child := AstNode_newBuilder().setKind(NodeKind_IDENTIFIER).setJsdoc(doc).buildLastT_()
		want := AstNode_newBuilder().addChild(child).addChild(child).setSourceFile(3).buildLastT_().bytes_()
		for lengthSize := int32(1); lengthSize <= 3; lengthSize++ {
			var w AstNodeWriter
			w.writeVarint(1, 1)
			w.clear()
			for i := 0; i < 2; i++ {
				start := w.startMessage(AstNode_CHILD_FIELD_NUMBER, lengthSize)
				w.writeVarint(AstNode_KIND_FIELD_NUMBER, int64(NodeKind_IDENTIFIER.getNumber()))
				w.writeBytes(AstNode_JSDOC_FIELD_NUMBER, doc.bytes_())
				w.endMessage(start, lengthSize)
			}
			w.writeVarint(AstNode_SOURCE_FILE_FIELD_NUMBER, 3)
			if !bytes.Equal(w.toByteString().b_, want) {
				t.Errorf("a child with %d bytes, %d bytes for its length", size, lengthSize)
			}
		}
	}
	for _, v := range []int32{1, -1, 63, 64, -64, -65, 2147483647, -2147483648} {
		want := AstNode_newBuilder().setDoubleValue(float64(v) / 3).setRelativeLine(v).setBooleanProperties(int64(v) * 5).setType(v).buildLastT_().bytes_()
		var w AstNodeWriter
		w.writeDouble(AstNode_DOUBLE_VALUE_FIELD_NUMBER, float64(v)/3)
		w.writeVarint(AstNode_RELATIVE_LINE_FIELD_NUMBER, AstNodeWriter_encodeZigZag(v))
		w.writeVarint(AstNode_BOOLEAN_PROPERTIES_FIELD_NUMBER, int64(v)*5)
		w.writeVarint(AstNode_TYPE_FIELD_NUMBER, int64(v))
		if !bytes.Equal(w.bytes, want) {
			t.Errorf("fields with %d", v)
		}
	}
}
