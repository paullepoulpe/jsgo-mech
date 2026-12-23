package closure

// scopePool_ hands out the scopes below one root scope and their variables, from blocks of them
// (post-flip). The root scope owns it, so what one traversal makes is garbage when the traversal's
// scopes are, and no block holds on to those of another traversal.
type scopePool_ struct {
	scopes slab_[Scope]
	vars   slab_[Var]
	exts   slab_[scopeExt_]
}

// scopeExt_ holds the parts of a scope that most scopes never need.
type scopeExt_ struct {
	implicit [5]*Var             // by AbstractScope_ImplicitVar
	table    *TMap[strId_, *Var] // of all the variables, once there are more than scopeSmall_
	pool     *scopePool_         // of a root scope
}

// poolOf_ is the pool of the root scope: it is a few parents away, and in use.
func (this *Scope) poolOf_() *scopePool_ {
	for this.parent != nil {
		this = this.parent
	}
	return this.x_.pool
}

// scopeSmall_ is how many variables a scope has without a table: they are a ring, the last one's
// next_ being the first, in the order they were declared in.
const scopeSmall_ = 8

// globalVars_ is the number of variables of the global scope filled last.
var globalVars_ int32

func (this *Scope) ext_() *scopeExt_ {
	if this.x_ == nil {
		this.x_ = this.poolOf_().exts.next()
	}
	return this.x_
}

// ownVarId_ is the variable of the scope with this name, if it was declared.
func (this *Scope) ownVarId_(id strId_) *Var {
	if !this.names_.mayHave(id) || this.last_ == nil {
		return nil
	}
	if x := this.x_; x != nil && x.table != nil {
		return x.table.Get(id)
	}
	for v := this.last_.next_; ; v = v.next_ {
		if v.nameId_ == id {
			return v
		}
		if v == this.last_ {
			return nil
		}
	}
}

func (this *Scope) varCount_() int32 {
	if this.last_ == nil {
		return 0
	}
	if x := this.x_; x != nil && x.table != nil {
		return x.table.Len()
	}
	n := int32(1)
	for v := this.last_.next_; v != this.last_; v = v.next_ {
		n++
	}
	return n
}

func (this *Scope) link_(v *Var) {
	this.names_.add(v.nameId_)
	if last := this.last_; last == nil {
		v.next_ = v
	} else {
		v.next_, last.next_ = last.next_, v
	}
	this.last_ = v
	if x := this.x_; x != nil && x.table != nil {
		if x.table.insert_(v.nameId_, v); this.isGlobal() {
			globalVars_ = x.table.Len()
		}
	} else if this.varCount_() > scopeSmall_ {
		t := newTMapN_(tc_strId, tc_p_Var, 2*scopeSmall_)
		if this.isGlobal() { // as large as the global scope made before
			t.presize_(globalVars_)
		}
		for w := v.next_; ; w = w.next_ {
			if t.insert_(w.nameId_, w); w == v {
				break
			}
		}
		this.ext_().table = t
	}
}

func (this *Scope) unlink_(v *Var) {
	before := this.last_
	for before.next_ != v {
		before = before.next_
	}
	if before == v {
		this.last_ = nil
	} else if before.next_ = v.next_; v == this.last_ {
		this.last_ = before
	}
	if x := this.x_; x != nil && x.table != nil {
		if x.table.Delete(v.nameId_); this.last_ == nil {
			x.table = nil
		}
	}
}

// scopeVarsView_ is a scope as the Iterable of its variables.
type scopeVarsView_ Scope

func (s *scopeVarsView_) iterator() Iterator          { return s.iterator_t() }
func (s *scopeVarsView_) iterator_t() IteratorT[*Var] { return &scopeVarsIter_{s: s} }

// step_t gives the i-th variable: a scope with a table takes it from there, any other one is short.
func (s *scopeVarsView_) step_t(i int) (*Var, int, bool) {
	if x := s.x_; x != nil && x.table != nil {
		return (*tvalsView_[strId_, *Var])(x.table).step_t(i)
	}
	if s.last_ == nil {
		return nil, i, false
	}
	v := s.last_.next_
	for n := i; n > 0; n-- {
		if v == s.last_ {
			return nil, i, false
		}
		v = v.next_
	}
	return v, i + 1, true
}

type scopeVarsIter_ struct {
	s *scopeVarsView_
	i int
}

func (it *scopeVarsIter_) hasNext() bool {
	_, _, ok := it.s.step_t(it.i)
	return ok
}

func (it *scopeVarsIter_) next_t() *Var {
	v, i, ok := it.s.step_t(it.i)
	if !ok {
		panic(new_NoSuchElementException_0().self())
	}
	it.i = i
	return v
}

func (it *scopeVarsIter_) next() any { return it.next_t() }
