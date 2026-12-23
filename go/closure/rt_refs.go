package closure

import "iter"

// refs_ is the list of a ReferenceCollection: the methods of TList that its passes call, without
// the header of a list that erased code can see.
type refs_ struct{ items []*Reference }

func (l *refs_) size() int32 { return int32(len(l.items)) }

func (l *refs_) isEmpty() bool { return len(l.items) == 0 }

func (l *refs_) get(i int32) *Reference { return l.items[i] }

// add: the longer arrays come from a block as the references themselves do.
func (l *refs_) add(r *Reference) {
	if n := len(l.items); n == cap(l.items) && n <= 64 {
		l.items = append(refRoom_.cut(max(2*n, 4))[:0], l.items...)
	}
	l.items = append(l.items, r)
}

var refRoom_ gslab_[*Reference]

func (l *refs_) All() iter.Seq[*Reference] {
	return func(yield func(*Reference) bool) {
		for i := 0; i < len(l.items); i++ {
			if !yield(l.items[i]) {
				return
			}
		}
	}
}

func (l *refs_) view_() ListT[*Reference] { return slicePtrViewT_(tc_p_Reference, &l.items) }
