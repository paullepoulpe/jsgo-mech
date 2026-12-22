package closure

import "testing"

func TestEdgeList(t *testing.T) {
	type E = LinkedDirectedGraph_LinkedDiGraphEdge[Node, ControlFlowGraph_Branch]
	all := []*E{{}, {}, {}, {}, {}}
	for n := 0; n <= len(all); n++ {
		var l edgeList_[E]
		check := func(when string) {
			t.Helper()
			if int(l.size()) != n || l.isEmpty() != (n == 0) {
				t.Fatalf("%s: size %d, want %d", when, l.size(), n)
			}
			i := 0
			for e := range l.All() {
				if e != all[i] || l.get(int32(i)) != e {
					t.Fatalf("%s: edge %d of %d", when, i, n)
				}
				i++
			}
			it := l.each()
			for i = 0; it.next(); i++ {
				if it.v != all[i] {
					t.Fatalf("%s: step %d of %d", when, i, n)
				}
			}
			if i != n {
				t.Fatalf("%s: %d steps, want %d", when, i, n)
			}
		}
		for _, e := range all[:n] {
			l.add(e)
		}
		check("added")
		c := tc_p_LinkedDirectedGraph_LinkedDiGraphEdge_N__E_[Node, ControlFlowGraph_Branch]()
		if m := l.list(c); m.c != c {
			t.Fatal("the list does not know how to box an edge")
		}
		check("as a list")
	}
}
