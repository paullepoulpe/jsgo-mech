package closure

import (
	"fmt"
	"testing"
)

func TestRslab(t *testing.T) {
	type item struct{ a, b int }
	var s rslab_[item]
	first := map[*item]bool{}
	for round := 0; round < 3; round++ {
		seen := map[*item]bool{}
		for i := 0; i < 100; i++ {
			x := s.next()
			if *x != (item{}) || seen[x] || round > 0 && !first[x] {
				t.Fatalf("round %d, object %d: %v", round, i, *x)
			}
			seen[x] = true
			*x = item{i, round}
		}
		if round == 0 {
			first = seen
		}
		s.reset()
	}
	for x := range first {
		if *x != (item{}) {
			t.Fatal("reset left", *x)
		}
	}
}

// TestCfgReuse builds graphs in turn, each in the memory of the one before.
func TestCfgReuse(t *testing.T) {
	cfgFree_ = nil
	show := func(n int) (*ControlFlowAnalysis_AstControlFlowGraph, string) {
		g := new_ControlFlowAnalysis_AstControlFlowGraph(Node(1), true)
		for i := 2; i <= n; i++ {
			g.createNode_Object_rDiGraphNode_rLinkedDiGraphNode(Node(i))
			g.up_DiGraph().connect(Node(i-1), ControlFlowGraph_Branch_UNCOND, Node(i))
		}
		out := ""
		for i := 1; i <= n+1; i++ {
			if x := g.getNode_Object_rDiGraphNode_rLinkedDiGraphNode(Node(i)); x == nil {
				out += "- "
			} else {
				out += fmt.Sprint(x.getValue(), x.getInEdges_rListOf_LinkedDiGraphEdge().size(), x.getOutEdges_rListOf_LinkedDiGraphEdge().size(), x.getAnnotationUntyped(), " ")
			}
		}
		return g, out
	}
	var last *ControlFlowAnalysis_AstControlFlowGraph
	for _, n := range []int{3, 40, 5, 200, 2, 12} {
		cfgFree_ = nil
		_, want := show(n)
		if last != nil {
			releaseCfg_(last.up_ControlFlowGraph())
		}
		g, got := show(n)
		if got != want {
			t.Fatalf("%d nodes: %s, want %s", n, got, want)
		}
		if last != nil && g != last {
			t.Fatal("not used again")
		}
		if int(g.getNodes_rCollectionOf_DiGraphNode_rCollectionOf_LinkedDiGraphNode().size()) != n+1 {
			t.Fatal("size")
		}
		s := flowStates_[Node](&g.states_, n)
		for i := range s {
			if s[i] != (DataFlowAnalysis_LinearFlowState[Node]{}) {
				t.Fatal("a state is not new")
			}
			s[i].in = Node(7)
		}
		if n > 1 && &flowStates_[Node](&g.states_, n)[0] == &s[0] {
			t.Fatal("the states of two analyses are one")
		}
		if last != nil && g.queues_[1] == nil {
			t.Fatal("the queue was not kept")
		}
		if g.queues_[1] == nil {
			g.queues_[1] = new_DataFlowAnalysis_UniqueQueue[*LinkedDirectedGraph_LinkedDiGraphNode[Node, ControlFlowGraph_Branch]](g.getOptionalNodeComparator(true))
		}
		q := g.queues_[1]
		if q.clear(); !q.isEmpty() {
			t.Fatal("the queue holds nodes of the graph before")
		}
		x := g.getNode_Object_rDiGraphNode_rLinkedDiGraphNode(Node(1))
		q.add(x)
		q.add(x)
		if q.removeFirst() != x || !q.isEmpty() {
			t.Fatal("a node is in the queue once")
		}
		q.add(x) // left behind, as by an analysis that failed
		last = g
	}
	cfgFree_ = nil
}
