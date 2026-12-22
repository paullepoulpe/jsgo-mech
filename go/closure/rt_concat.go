package closure

import "slices"

// concatIter_ is Iterables.unmodifiableIterable(Iterables.concat(lists)).iterator().
type concatIter_[V any] struct {
	lists IteratorT[ListT[V]]
	l     ListT[V]
	i     int32
}

func (it *concatIter_[V]) hasNext() bool {
	for it.l == nil || it.i >= it.l.size() {
		if !it.lists.hasNext() {
			return false
		}
		it.l, it.i = it.lists.next_t(), 0
	}
	return true
}

func (it *concatIter_[V]) next() any {
	if !it.hasNext() {
		panic(new_NoSuchElementException_0().self())
	}
	it.i++
	return boxT_(it.l.get_t(it.i - 1))
}

func (it *concatIter_[V]) remove() { throwUOE_() }

// sortByStrings_ is xs.sort(comparing(k1).thenComparing(k2)), for keys that do not change during
// the sort: each is made once.
func sortByStrings_[T any](xs []T, k1, k2 func(T) string) {
	type keyed struct {
		a, b string
		x    T
	}
	ks := make([]keyed, len(xs))
	for i, x := range xs {
		ks[i] = keyed{k1(x), k2(x), x}
	}
	slices.SortStableFunc(ks, func(p, q keyed) int {
		if c := compareStrNat_(p.a, q.a); c != 0 {
			return int(c)
		}
		return int(compareStrNat_(p.b, q.b))
	})
	for i, k := range ks {
		xs[i] = k.x
	}
}
