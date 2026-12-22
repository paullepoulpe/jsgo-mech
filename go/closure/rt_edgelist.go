package closure

import "iter"

// edgeList_ holds the edges at one end of a graph node (post-flip). Most nodes have one or two: those
// are held in place. The third one, or a caller that needs a List, moves them all to a TList.
type edgeList_[E any] struct {
	a, b *E
	more *TList[*E]
}

func (l *edgeList_[E]) size() int32 {
	if l.more != nil {
		return l.more.size()
	}
	if l.a == nil {
		return 0
	}
	if l.b == nil {
		return 1
	}
	return 2
}

func (l *edgeList_[E]) isEmpty() bool { return l.size() == 0 }

func (l *edgeList_[E]) add(e *E) bool {
	switch {
	case l.more != nil:
		return l.more.add(e)
	case l.a == nil:
		l.a = e
	case l.b == nil:
		l.b = e
	default:
		l.spill()
		return l.more.add(e)
	}
	return true
}

func (l *edgeList_[E]) get(i int32) *E {
	if l.more != nil {
		return l.more.get(i)
	}
	if i < 0 || i >= l.size() {
		panic(new_IndexOutOfBoundsException_String("Index " + istr_(int64(i)) + " out of bounds for length " + istr_(int64(l.size()))).self())
	}
	if i == 0 {
		return l.a
	}
	return l.b
}

// list is the edges as a list, which from now on holds them.
func (l *edgeList_[E]) list(c *tconv_[*E]) *TList[*E] {
	if l.more == nil {
		l.spill()
	}
	l.more.c = c // spill does not know it, and only a List's boxed elements need it
	return l.more
}

func (l *edgeList_[E]) spill() {
	o := &struct { // the list and its first room in one object
		TList[*E]
		v [5]*E
	}{}
	m := &o.TList
	m.items = o.v[:0]
	if l.a != nil {
		m.items = append(m.items, l.a)
	}
	if l.b != nil {
		m.items = append(m.items, l.b)
	}
	l.a, l.b, l.more = nil, nil, m
}

// All yields the edges; an edge added meanwhile is yielded too, as from a TList.
func (l *edgeList_[E]) All() iter.Seq[*E] {
	return func(yield func(*E) bool) {
		for i := int32(0); i < l.size(); i++ {
			if !yield(l.get(i)) {
				return
			}
		}
	}
}

type edgeEach_[E any] struct {
	l *edgeList_[E]
	i int32
	v *E
}

func (l *edgeList_[E]) each() edgeEach_[E] { return edgeEach_[E]{l: l} }

func (it *edgeEach_[E]) next() bool {
	if it.i >= it.l.size() {
		return false
	}
	it.v = it.l.get(it.i)
	it.i++
	return true
}
