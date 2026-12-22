package closure

import "strings"

// Scopes find their variables by the id of the name (post-flip): a name is a string of a node, whose
// id the node holds, so a lookup compares numbers and neither hashes nor reads the name. The name is
// turned into its id once, not for each scope up to the variable's.

// strId_ is the id strid_ gives a string.
type strId_ uint32

var tc_strId = &tconv_[strId_]{
	box:   func(v strId_) any { return strobj_(strid_str_(uint32(v))) },
	unbox: func(v any) strId_ { return strId_(strid_(str_(v))) },
}

// strMeta_ holds what the scopes ask of a name again and again, by its id: the id of its root (the
// part before the first dot, or all of it) and its Java hash code. An entry is made on first use.
var strMeta_ []strMetaEnt_

type strMetaEnt_ struct {
	root strId_ // 0: no entry yet
	hash int32
}

func strMetaOf_(id strId_) *strMetaEnt_ {
	if int(id) >= len(strMeta_) {
		strMeta_ = append(strMeta_, make([]strMetaEnt_, max(int(strTab_.n), 2*len(strMeta_))-len(strMeta_))...)
	}
	e := &strMeta_[id]
	if e.root == 0 {
		s := strid_str_(uint32(id))
		root := id
		if dot := strings.IndexByte(s, '.'); dot >= 0 {
			root = strId_(strid_(s[:dot]))
		}
		*e = strMetaEnt_{root, String_hashCode(s)}
	}
	return e
}

func strRootId_(id strId_) strId_ { return strMetaOf_(id).root }
func strHashId_(id strId_) int32  { return strMetaOf_(id).hash }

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
		if vars := scope.vars; !scope.names_.mayHave(id) {
			// not in this one, and only the scope itself was read to know it
		} else if vars.x == nil { // a small table is searched in place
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
		if vars := scope.vars; !scope.names_.mayHave(id) {
			// not in this one, and only the scope itself was read to know it
		} else if vars.x == nil { // a small table is searched in place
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

// idSet_ is a set of string ids that is made once and then asked about every name of a program.
type idSet_ struct{ bits []uint64 }

func (s *idSet_) add(id uint32) {
	if n := int(id>>6) + 1; n > len(s.bits) {
		s.bits = append(s.bits, make([]uint64, n-len(s.bits))...)
	}
	s.bits[id>>6] |= 1 << (id & 63)
}

func (s *idSet_) has(id uint32) bool {
	i := id >> 6
	return int(i) < len(s.bits) && s.bits[i]>>(id&63)&1 != 0
}

// scopeNames_ says of an id that no variable of a scope has it, or that one may: one bit for all the
// ids with the same low six bits. Most of the scopes a name is looked up in do not declare it.
type scopeNames_ uint64

func (s *scopeNames_) add(id strId_) { *s |= 1 << (id & 63) }

func (s scopeNames_) mayHave(id strId_) bool { return s>>(id&63)&1 != 0 }
