package closure

// slab_ hands out zeroed objects of one class from blocks of them: one allocation for many
// objects (post-flip step slabs). The blocks grow from 4 objects to 32, so that a small graph
// does not pay for a large block. A block is garbage when none of its objects is reachable.
type slab_[T any] struct {
	block []T
	n     int // objects of block handed out
}

func (s *slab_[T]) next() *T {
	if s.n == len(s.block) {
		s.more()
	}
	x := &s.block[s.n]
	s.n++
	return x
}

//go:noinline
func (s *slab_[T]) more() {
	s.block = make([]T, min(max(2*len(s.block), 4), 32))
	s.n = 0
}

// gslab_ is slab_ for the block that a class keeps in a variable: dropSlabs_ lets go of it, else
// the last objects of a pass would keep what they reach (post-flip).
type gslab_[T any] struct {
	slab_[T]
	open bool // in openSlabs_
}

func (s *gslab_[T]) next() *T {
	if s.n == len(s.block) {
		if s.more(); !s.open {
			s.open = true
			openSlabs_ = append(openSlabs_, s)
		}
	}
	x := &s.block[s.n]
	s.n++
	return x
}

func (s *gslab_[T]) drop_() { *s = gslab_[T]{} }

var openSlabs_ []interface{ drop_() }

// dropSlabs_ is called after each pass.
func dropSlabs_() {
	for _, s := range openSlabs_ {
		s.drop_()
	}
	openSlabs_ = openSlabs_[:0]
}
