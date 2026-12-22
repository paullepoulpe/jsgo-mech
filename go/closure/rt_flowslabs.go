package closure

// The parts of flow scopes come from blocks: those made together, for one function, are dropped together
// (post-flip).
var (
	flowScopes_     slab_[LinkedFlowScope]
	flowOverlays_   slab_[LinkedFlowScope_OverlayScope]
	flowSlots_      slab_[LinkedFlowScope_OverlaySlot]
	flowScopeNodes_ slab_[HamtPMap[*TypedScope, *LinkedFlowScope_OverlayScope]]
	flowSlotNodes_  slab_[HamtPMap[strId_, *LinkedFlowScope_OverlaySlot]]
)

// newHamtNode_ is a zero HamtPMap: the two maps of flow scopes have blocks for their nodes.
func newHamtNode_[K comparable, V comparable]() *HamtPMap[K, V] {
	var n *HamtPMap[K, V]
	switch p := any(&n).(type) {
	case **HamtPMap[*TypedScope, *LinkedFlowScope_OverlayScope]:
		*p = flowScopeNodes_.next()
	case **HamtPMap[strId_, *LinkedFlowScope_OverlaySlot]:
		*p = flowSlotNodes_.next()
	default:
		n = &HamtPMap[K, V]{}
	}
	return n
}
