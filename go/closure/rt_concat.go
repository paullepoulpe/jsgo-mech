package closure

import "slices"

// concatIter_ is Iterables.unmodifiableIterable(Iterables.concat(m.values())).iterator().
type concatIter_[K comparable, V any] struct {
	m  *TMap[K, ListT[V]]
	at int // the position after l's in m
	l  ListT[V]
	i  int32
}

func (it *concatIter_[K, V]) hasNext() bool {
	for it.l == nil || it.i >= it.l.size() {
		it.at = max(it.at, it.m.first())
		for it.at < len(it.m.keys) && it.m.isDead(it.at) {
			it.at++
		}
		if it.at >= len(it.m.keys) {
			return false
		}
		it.l, it.i = it.m.vals[it.at], 0
		it.at++
	}
	return true
}

func (it *concatIter_[K, V]) next() any {
	if !it.hasNext() {
		panic(new_NoSuchElementException_0().self())
	}
	it.i++
	return boxT_(it.l.get_t(it.i - 1))
}

func (it *concatIter_[K, V]) remove() { throwUOE_() }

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
