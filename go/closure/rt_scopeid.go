package closure

// Scopes find their variables by the id of the name (post-flip): a name is a string of a node, whose
// id the node holds, so a lookup compares numbers and neither hashes nor reads the name. The name is
// turned into its id once, not for each scope up to the variable's.

// strId_ is the id strid_ gives a string.
type strId_ uint32

var tc_strId = &tconv_[strId_]{
	box:   func(v strId_) any { return strobj_(strid_str_(uint32(v))) },
	unbox: func(v any) strId_ { return strId_(strid_(str_(v))) },
}

// implicitVarNames_ are the names of the implicit variables in the order of AbstractScope_ImplicitVar:
// their ids are the first ones after the empty string's.
var implicitVarNames_ = [...]string{"arguments", "exports", "super", "this"}

// implicitVarOf_ is AbstractScope_ImplicitVar_of of the name with this id.
func implicitVarOf_(id strId_) AbstractScope_ImplicitVar {
	if id-2 < strId_(len(implicitVarNames_)) {
		return AbstractScope_ImplicitVar(id - 1)
	}
	return 0
}

// getVarId_ is getVar of the name with this id.
func (this *Scope) getVarId_(id strId_) *Var {
	implicit := implicitVarOf_(id)
	for scope := this; scope != nil; scope = scope.parent {
		if vars := scope.vars; vars.x == nil { // a small table is searched in place
			for i, k := range vars.keys {
				if k == id {
					return vars.vals[i]
				}
			}
		} else if i := vars.find(id); i >= 0 {
			return vars.vals[i]
		}
		if implicit != 0 {
			if v := scope.getOwnImplicitSlot(implicit); v != nil {
				return v
			}
		}
	}
	return nil
}

// getVarId_ is getVarSuper of the name with this id.
func (this *TypedScope) getVarSuperId_(id strId_) *TypedVar {
	implicit := implicitVarOf_(id)
	for scope := this; scope != nil; scope = scope.getParent_rTypedScope() {
		if vars := scope.vars; vars.x == nil { // a small table is searched in place
			for i, k := range vars.keys {
				if k == id {
					return vars.vals[i]
				}
			}
		} else if i := vars.find(id); i >= 0 {
			return vars.vals[i]
		}
		if implicit != 0 {
			if v := scope.getOwnImplicitSlot(implicit); v != nil {
				return v
			}
		}
	}
	return nil
}

// getVarId_ is getVar of the name with this id.
func (this *NodeTraversal) getVarId_(id strId_) *Var {
	if implicitVarOf_(id) == 0 {
		return this.getAbstractScope_1(this.getInnermostNonEmptyDepth()).untyped().getVarId_(id)
	}
	return this.getScope().getVarId_(id)
}
