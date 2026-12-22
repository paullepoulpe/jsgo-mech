package closure

// The control flow graph of a function is dropped when the function's analysis or traversal ends;
// the next function's is built in the same memory (post-flip). Java makes a graph per function.

var cfgFree_ []*ControlFlowAnalysis_AstControlFlowGraph

// cfgNext_ is a graph as &ControlFlowAnalysis_AstControlFlowGraph{} is, maybe with room.
func cfgNext_() *ControlFlowAnalysis_AstControlFlowGraph {
	n := len(cfgFree_)
	if n == 0 {
		return &ControlFlowAnalysis_AstControlFlowGraph{}
	}
	g := cfgFree_[n-1]
	cfgFree_[n-1] = nil
	cfgFree_ = cfgFree_[:n-1]
	return g
}

// releaseCfg_ takes back a graph that nothing refers to any more, its nodes and edges included.
func releaseCfg_(cfg *ControlFlowGraph[Node]) {
	g, ok := cfg.self().(*ControlFlowAnalysis_AstControlFlowGraph)
	if !ok || len(g.nodes_.keys) > 2048 || len(cfgFree_) == 16 { // a huge one is not worth keeping
		return
	}
	d := g.up_LinkedDirectedGraph()
	d.slab_AnnotatedLinkedDiGraphEdge_.reset()
	d.slab_AnnotatedLinkedDiGraphNode_.reset()
	d.nodes_.reuse_()
	nodes, edges, m := d.slab_AnnotatedLinkedDiGraphNode_, d.slab_AnnotatedLinkedDiGraphEdge_, d.nodes_
	states, queues := g.states_, g.queues_
	if states != nil {
		states.free_()
	}
	*g = ControlFlowAnalysis_AstControlFlowGraph{}
	d.slab_AnnotatedLinkedDiGraphNode_, d.slab_AnnotatedLinkedDiGraphEdge_, d.nodes_, g.states_, g.queues_ = nodes, edges, m, states, queues
	cfgFree_ = append(cfgFree_, g)
}

// reuse_ is Clear for a map of the same use: its index keeps its size.
func (m *TMap[K, V]) reuse_() {
	var slots []uint64
	if m.x != nil {
		slots = m.x.slots
	}
	if m.Clear(); slots != nil {
		clear(slots)
		m.x.slots = slots
	}
}

// flowRoom_ holds the states of the nodes of a graph for one lattice.
type flowRoom_[L comparable] struct {
	s    []DataFlowAnalysis_LinearFlowState[L]
	free bool
}

func (r *flowRoom_[L]) free_() {
	clear(r.s)
	r.s, r.free = r.s[:0], true
}

// flowStates_ is n zeroed states, in the room of a graph used before if no analysis has it.
func flowStates_[L comparable](room *interface{ free_() }, n int) []DataFlowAnalysis_LinearFlowState[L] {
	r, ok := (*room).(*flowRoom_[L])
	if !ok || !r.free || cap(r.s) < n {
		r = &flowRoom_[L]{s: make([]DataFlowAnalysis_LinearFlowState[L], n)}
		*room = r
		return r.s
	}
	r.s, r.free = r.s[:n], false
	return r.s
}
