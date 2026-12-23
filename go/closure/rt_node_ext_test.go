package closure

import (
	"math/rand"
	"testing"
)

// A node with a side entry is marked, whatever way it got it (getJSDocInfo and getInputId trust the mark).
func TestNodeExtMark(t *testing.T) {
	rnd := rand.New(rand.NewSource(1))
	props := Node_Prop_values()
	var nodes []Node
	for i := 0; i < 40; i++ {
		nodes = append(nodes, IR_name("a"))
	}
	n0 := nodes[0]
	n0.putProp(Node_Prop_JSDOC_INFO, "doc")
	if n0.ts_().ext_ == 0 {
		t.Fatal("not marked by putProp")
	}
	marked := 0
	for i := 0; i < 200000; i++ {
		n, o := nodes[rnd.Intn(len(nodes))], nodes[rnd.Intn(len(nodes))]
		p := props[rnd.Intn(len(props))]
		switch rnd.Intn(8) {
		case 0:
			n.putIntProp(p, int32(rnd.Intn(4)))
		case 1:
			if p != Node_Prop_SOURCE_FILE {
				n.putProp(p, "x")
			}
		case 2, 3:
			n.removeProp(p)
		case 4:
			n.propListHead_copy_(o)
		case 5:
			n.propListHead_set_(o.propListHead_get_())
		case 6:
			n.pushIntProp_(p, int32(1+rnd.Intn(3))) // (Java has no item for 0)
		case 7:
			n.propListHead_set_(nil)
		}
		if n.propListHead_p_().aux&1 != 0 {
			marked++
			if n.ts_().ext_ == 0 {
				t.Fatalf("step %d: a side entry and no mark", i)
			}
		}
	}
	if marked < 1000 {
		t.Fatal("the test made too few side entries:", marked)
	}
}
