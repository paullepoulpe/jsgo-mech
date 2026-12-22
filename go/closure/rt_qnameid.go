package closure

// Qualified names (post-flip runtime): a.b.c is the name a.b and the property c, so its string is
// found by the ids of the two, and made only the first time anyone asks for it.

// qnames_ is an open-addressed table of the qualified names with a dot; id 0 for a free place.
var (
	qnames_  = make([]qnameEnt_, 1<<12)
	qnamesN_ int
)

type qnameEnt_ struct {
	left, prop uint32 // the ids of the parts
	id         uint32 // the id of left + "." + prop
}

func qnameSlot_(left, prop uint32, n int) uint32 {
	return uint32((uint64(left)<<32|uint64(prop))*0x9E3779B97F4A7C15>>32) & uint32(n-1)
}

// getQualifiedNameId_ is the id of getQualifiedName(): that of "" for a node that is not a
// qualified name.
func (this Node) getQualifiedNameId_() uint32 {
	switch this.ns_().token {
	case tokOrd1_NAME:
		return this.getStringId_()
	case tokOrd1_GETPROP:
		left := this.ns_().first.getQualifiedNameId_()
		if left == 1 {
			return 1
		}
		return qnameOf_(left, this.getStringId_())
	case tokOrd1_THIS:
		return uint32(AbstractScope_ImplicitVar_THIS) + 1
	case tokOrd1_SUPER:
		return uint32(AbstractScope_ImplicitVar_SUPER) + 1
	}
	return 1
}

func qnameOf_(left, prop uint32) uint32 {
	j := qnameSlot_(left, prop, len(qnames_))
	for ; ; j = (j + 1) & uint32(len(qnames_)-1) {
		e := &qnames_[j]
		if e.left == left && e.prop == prop && e.id != 0 {
			return e.id
		}
		if e.id == 0 {
			break
		}
	}
	id := strid_(strid_str_(left) + "." + strid_str_(prop))
	qnames_[j] = qnameEnt_{left, prop, id}
	if qnamesN_++; 2*qnamesN_ > len(qnames_) {
		old := qnames_
		qnames_ = make([]qnameEnt_, 2*len(old))
		for _, e := range old {
			if e.id != 0 {
				j := qnameSlot_(e.left, e.prop, len(qnames_))
				for qnames_[j].id != 0 {
					j = (j + 1) & uint32(len(qnames_)-1)
				}
				qnames_[j] = e
			}
		}
	}
	return id
}
