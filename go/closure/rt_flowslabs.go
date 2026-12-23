package closure

// The parts of flow scopes come from blocks: those made together, for one function, are dropped together
// (post-flip).
var (
	flowScopes_     slab_[LinkedFlowScope]
	flowOverlays_   slab_[LinkedFlowScope_OverlayScope]
	flowSlots_      slab_[LinkedFlowScope_OverlaySlot]
	flowScopeNodes_ slab_[HamtPMap[*TypedScope, *LinkedFlowScope_OverlayScope]]
	flowSlotNodes_  slab_[HamtPMap[strId_, *LinkedFlowScope_OverlaySlot]]
	flowUseNodes_   slab_[HamtPMap[*Var, *HamtPMap[Node, Node]]] // of MaybeReachingVariableUse
	flowNodeNodes_  slab_[HamtPMap[Node, Node]]
)

// newHamtNode_ is a zero HamtPMap: the two maps of flow scopes have blocks for their nodes.
func newHamtNode_[K comparable, V comparable]() *HamtPMap[K, V] {
	var n *HamtPMap[K, V]
	switch p := any(&n).(type) {
	case **HamtPMap[*TypedScope, *LinkedFlowScope_OverlayScope]:
		*p = flowScopeNodes_.next()
	case **HamtPMap[strId_, *LinkedFlowScope_OverlaySlot]:
		*p = flowSlotNodes_.next()
	case **HamtPMap[*Var, *HamtPMap[Node, Node]]:
		*p = flowUseNodes_.next()
	case **HamtPMap[Node, Node]:
		*p = flowNodeNodes_.next()
	default:
		n = &HamtPMap[K, V]{}
	}
	return n
}

// Their arrays of children are cut from blocks too: a new version of a map shares all but a few
// of its nodes and arrays with the one before, so they live about as long as each other.
var (
	flowScopeKids_ hamtKids_[*TypedScope, *LinkedFlowScope_OverlayScope]
	flowSlotKids_  hamtKids_[strId_, *LinkedFlowScope_OverlaySlot]
	flowUseKids_   hamtKids_[*Var, *HamtPMap[Node, Node]]
	flowNodeKids_  hamtKids_[Node, Node]
)

type hamtKids_[K comparable, V comparable] struct {
	block []*HamtPMap[K, V] // what is left
	size  int
}

func (r *hamtKids_[K, V]) of(n int) []*HamtPMap[K, V] {
	if n > 16 {
		return make([]*HamtPMap[K, V], n)
	}
	if len(r.block) < n {
		r.size = min(max(2*r.size, 16), 256)
		r.block = make([]*HamtPMap[K, V], r.size)
	}
	a := r.block[:n:n]
	r.block = r.block[n:]
	return a
}

// newHamtKids_ is a zero array of n children.
func newHamtKids_[K comparable, V comparable](n int) []*HamtPMap[K, V] {
	var a []*HamtPMap[K, V]
	switch p := any(&a).(type) {
	case *[]*HamtPMap[*TypedScope, *LinkedFlowScope_OverlayScope]:
		*p = flowScopeKids_.of(n)
	case *[]*HamtPMap[strId_, *LinkedFlowScope_OverlaySlot]:
		*p = flowSlotKids_.of(n)
	case *[]*HamtPMap[*Var, *HamtPMap[Node, Node]]:
		*p = flowUseKids_.of(n)
	case *[]*HamtPMap[Node, Node]:
		*p = flowNodeKids_.of(n)
	default:
		a = make([]*HamtPMap[K, V], n)
	}
	return a
}

// dropFlowSlabs_ lets go of the open blocks (dropSlabs_).
func dropFlowSlabs_() {
	flowScopes_, flowOverlays_, flowSlots_ = slab_[LinkedFlowScope]{}, slab_[LinkedFlowScope_OverlayScope]{}, slab_[LinkedFlowScope_OverlaySlot]{}
	flowScopeNodes_, flowSlotNodes_ = slab_[HamtPMap[*TypedScope, *LinkedFlowScope_OverlayScope]]{}, slab_[HamtPMap[strId_, *LinkedFlowScope_OverlaySlot]]{}
	flowScopeKids_, flowSlotKids_ = hamtKids_[*TypedScope, *LinkedFlowScope_OverlayScope]{}, hamtKids_[strId_, *LinkedFlowScope_OverlaySlot]{}
	flowUseNodes_, flowNodeNodes_ = slab_[HamtPMap[*Var, *HamtPMap[Node, Node]]]{}, slab_[HamtPMap[Node, Node]]{}
	flowUseKids_, flowNodeKids_ = hamtKids_[*Var, *HamtPMap[Node, Node]]{}, hamtKids_[Node, Node]{}
}
