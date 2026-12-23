package closure

import (
	"testing"
	"unsafe"
)

// A node's records are 16 and 32 bytes, so none lies across two cache lines, and nodes with the same
// properties share them.
func TestNodeRecords(t *testing.T) {
	if n, c := unsafe.Sizeof(Node_ns_{}), unsafe.Sizeof(Node_cs_{}); n != 16 || c != 32 {
		t.Fatalf("the records of a node have %d and %d bytes", n, c)
	}
	file := StaticSourceFile(new_SimpleSourceFile("a.js", StaticSourceFile_SourceKind_STRONG))
	a, b := IR_name("a"), IR_name("b")
	for _, n := range []Node{a, b} {
		n.setStaticSourceFile(file)
		n.putBooleanProp(Node_Prop_SYNTHETIC, true)
	}
	if a.cs_().propListHead != b.cs_().propListHead || a.cs_().propListHead == 0 {
		t.Fatal("nodes with the same properties do not share them")
	}
	b.putBooleanProp(Node_Prop_FREE_CALL, true)
	if a.getBooleanProp(Node_Prop_FREE_CALL) || !b.getBooleanProp(Node_Prop_FREE_CALL) || !b.getBooleanProp(Node_Prop_SYNTHETIC) {
		t.Fatal("a change of one node was seen in another, or lost")
	}
	b.putBooleanProp(Node_Prop_FREE_CALL, false)
	if a.cs_().propListHead != b.cs_().propListHead {
		t.Fatal("the same properties again have another number")
	}
	// With a side entry a node's properties are its own.
	a.putProp(Node_Prop_JSDOC_INFO, "doc")
	b.propListHead_copy_(a)
	a.putIntProp(Node_Prop_SIDE_EFFECT_FLAGS, 3)
	if b.getIntProp(Node_Prop_SIDE_EFFECT_FLAGS) != 0 || a.getIntProp(Node_Prop_SIDE_EFFECT_FLAGS) != 3 || b.getProp(Node_Prop_JSDOC_INFO) != "doc" {
		t.Fatal("two nodes share a side entry")
	}
}
