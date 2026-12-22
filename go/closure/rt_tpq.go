package closure

// TPQueue is java.util.PriorityQueue<T> with its elements kept as T: no element is boxed and the
// comparator is called with the elements themselves. The heap moves are java.util.PriorityQueue's
// (siftUpUsingComparator, siftDownUsingComparator), so equal elements leave in the same order.
type TPQueue[T comparable] struct {
	es  []T
	cmp Comparator[T]
}

func newTPQueue_[T comparable](cmp Comparator[T]) *TPQueue[T] {
	q := &struct { // made with room for a few
		TPQueue[T]
		a [8]T
	}{}
	q.cmp, q.es = cmp, q.a[:0]
	return &q.TPQueue
}

func (q *TPQueue[T]) isEmpty() bool { return len(q.es) == 0 }

func (q *TPQueue[T]) add_t(x T) bool {
	var zero T
	if x == zero {
		panic(new_NullPointerException_0().self())
	}
	q.es = append(q.es, x)
	k, es := len(q.es)-1, q.es
	for k > 0 {
		parent := (k - 1) >> 1
		e := es[parent]
		if q.cmp(x, e) >= 0 {
			break
		}
		es[k] = e
		k = parent
	}
	es[k] = x
	return true
}

// poll_t is poll(): the least element, or null when there is none.
func (q *TPQueue[T]) poll_t() T {
	var zero T
	n := len(q.es) - 1
	if n < 0 {
		return zero
	}
	r, x := q.es[0], q.es[n]
	q.es[n] = zero
	q.es = q.es[:n]
	if n > 0 {
		es, k := q.es, 0
		for half := n >> 1; k < half; {
			child := 2*k + 1
			v := es[child]
			if right := child + 1; right < n && q.cmp(v, es[right]) > 0 {
				child, v = right, es[right]
			}
			if q.cmp(x, v) <= 0 {
				break
			}
			es[k] = v
			k = child
		}
		es[k] = x
	}
	return r
}

// remove_0_t is remove(): poll, or NoSuchElementException when there is none.
func (q *TPQueue[T]) remove_0_t() T {
	if len(q.es) == 0 {
		panic(new_NoSuchElementException_0().self())
	}
	return q.poll_t()
}

func (q *TPQueue[T]) clear() {
	clear(q.es)
	q.es = q.es[:0]
}

// workQueue_ is what a work list needs of its queue: a TPQueue, or a TDeque seen as a queue.
type workQueue_[T any] interface {
	isEmpty() bool
	add_t(T) bool
	poll_t() T
	clear()
}
