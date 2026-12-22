package closure

import "sync/atomic"

// queued_ is a node that knows which work queue it is in, so that the queue needs no set of its nodes.
type queued_ interface {
	comparable
	queuedIn_() *uint32
}

func (this *LinkedDirectedGraph_LinkedDiGraphNode[N, E]) queuedIn_() *uint32 { return &this.queued }

// queueIds_ gives each queue its number: a node that a queue left behind is in no other one.
var queueIds_ atomic.Uint32

// listCursor_ is the iterator of a typed list as a value.
type listCursor_[T any] struct {
	l *TList[T]
	i int
}

func (c *listCursor_[T]) hasNext() bool { return c.i < len(c.l.items) }

func (c *listCursor_[T]) next_t() T {
	if c.i >= len(c.l.items) {
		panic(new_NoSuchElementException_0().self())
	}
	c.i++
	return c.l.items[c.i-1]
}

// typedCopy_ is the elements of a typed collection of T, without boxing them; false for any other.
func typedCopy_[T any](from Iterable) ([]T, bool) {
	if _, erased := any((*T)(nil)).(*any); erased {
		return nil, false // two collections of Object may box the same element differently
	}
	s, ok := from.(stepperT_[T])
	if !ok {
		return nil, false
	}
	var xs []T
	if c, ok := from.(interface{ size() int32 }); ok {
		xs = make([]T, 0, c.size())
	}
	for i := 0; ; {
		x, next, ok := s.step_t(i)
		if !ok {
			return xs, true
		}
		xs, i = append(xs, x), next
	}
}
