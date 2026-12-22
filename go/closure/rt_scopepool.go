package closure

// scopePool_ hands out the scopes below one root scope and their variables, from blocks of them
// (post-flip). The root scope owns it, so what one traversal makes is garbage when the traversal's
// scopes are, and no block holds on to those of another traversal.
type scopePool_ struct {
	scopes slab_[Scope]
	vars   slab_[scopeVars_]
	more   slab_[Var]
}

// scopeVars_ is the table of a scope's variables, with room for four, and the first of them.
type scopeVars_ struct {
	TMap[strId_, *Var]
	v     [4]*Var
	k     [4]strId_
	first Var
}
