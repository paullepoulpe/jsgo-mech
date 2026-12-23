package closure

import (
	"testing"
	"unsafe"
)

// A node has 46 bytes: 2 for its token, 8 for its place among its
// siblings and children, 4 for its parent, 8 for properties and type, 4 for its name, 16 that are read seldom, and
// 4 for its own number. Nodes with the same properties share them.
func TestNodeRecords(t *testing.T) {
	if t1, n, w, h, c := unsafe.Sizeof(Node_ts_{}), unsafe.Sizeof(Node_ns_{}), unsafe.Sizeof(Node_ws_{}), unsafe.Sizeof(Node_hs_{}), unsafe.Sizeof(Node_cs_{}); t1 != 2 || n != 8 || w != 4 || h != 8 || c != 16 {
		t.Fatalf("the records of a node have %d, %d, %d, %d and %d bytes", t1, n, w, h, c)
	}
	file := StaticSourceFile(new_SimpleSourceFile("a.js", StaticSourceFile_SourceKind_STRONG))
	a, b := IR_name("a"), IR_name("b")
	for _, n := range []Node{a, b} {
		n.setStaticSourceFile(file)
		n.putBooleanProp(Node_Prop_SYNTHETIC, true)
	}
	if a.hs_().propListHead != b.hs_().propListHead || a.hs_().propListHead == 0 {
		t.Fatal("nodes with the same properties do not share them")
	}
	b.putBooleanProp(Node_Prop_FREE_CALL, true)
	if a.getBooleanProp(Node_Prop_FREE_CALL) || !b.getBooleanProp(Node_Prop_FREE_CALL) || !b.getBooleanProp(Node_Prop_SYNTHETIC) {
		t.Fatal("a change of one node was seen in another, or lost")
	}
	b.putBooleanProp(Node_Prop_FREE_CALL, false)
	if a.hs_().propListHead != b.hs_().propListHead {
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
