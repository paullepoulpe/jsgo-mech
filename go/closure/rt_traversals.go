package closure

// A NodeTraversal is made for each tree or scope a pass visits, and nothing refers to it once the tree is
// visited: it then serves the next one (post-flip). One whose visit throws is dropped.
var spareTraversals_ []*NodeTraversal

func takeTraversal_(builder *NodeTraversal_Builder) *NodeTraversal {
	n := len(spareTraversals_)
	if n == 0 {
		return new_NodeTraversal(builder)
	}
	t := spareTraversals_[n-1]
	spareTraversals_ = spareTraversals_[:n-1]
	t.init_NodeTraversal(builder)
	return t
}

func giveTraversal_(t *NodeTraversal) {
	*t = NodeTraversal{}
	spareTraversals_ = append(spareTraversals_, t)
}

func (this *NodeTraversal_Builder) traverseScopeRoot_(scopeRoot Node) {
	t := takeTraversal_(this)
	t.traverseScopeRoot(scopeRoot)
	giveTraversal_(t)
}
