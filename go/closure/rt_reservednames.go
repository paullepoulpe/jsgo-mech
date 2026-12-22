package closure

import "slices"

// reservedNames_ is the set TypedScope.reservedNames: names are only ever taken out of it. Few names are
// a slice of a shared array, which is garbage once each scope with a part of it is built (post-flip).
type reservedNames_ struct {
	few  []string
	many *TSet[string]
}

var reservedRoom_ []string

func (r *reservedNames_) copyOf_(names *TSet[string]) {
	n := int(names.Len())
	if n > 16 {
		r.many = tsetCopy_(tc_string, names)
		return
	}
	if n == 0 {
		return
	}
	if cap(reservedRoom_)-len(reservedRoom_) < n {
		reservedRoom_ = make([]string, 0, 64)
	}
	at := len(reservedRoom_)
	for name := range names.All() {
		reservedRoom_ = append(reservedRoom_, name)
	}
	r.few = reservedRoom_[at:len(reservedRoom_):len(reservedRoom_)]
}

func (r *reservedNames_) IsEmpty() bool {
	return len(r.few) == 0 && (r.many == nil || r.many.IsEmpty())
}

func (r *reservedNames_) Has(name string) bool {
	return slices.Contains(r.few, name) || r.many != nil && r.many.Has(name)
}

func (r *reservedNames_) Delete(name string) {
	if r.many != nil {
		r.many.Delete(name)
	} else if i := slices.Index(r.few, name); i >= 0 {
		r.few = slices.Delete(r.few, i, i+1)
	}
}

// asSetT_ is the set itself, for a message.
func (r *reservedNames_) asSetT_() SetT[string] {
	if r.many != nil {
		return r.many.asSetT()
	}
	s := newTSet_(tc_string)
	for _, name := range r.few {
		s.Add(name)
	}
	return s.asSetT()
}
