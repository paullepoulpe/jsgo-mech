package closure

import "unsafe"

// slab_ hands out zeroed objects of one class from blocks of them: one allocation for many
// objects (post-flip step slabs). The blocks grow from 4 objects to 32 or a page of them, so that a small graph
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
	s.block = make([]T, min(max(2*len(s.block), 4), slabMax_[T]()))
	s.n = 0
}

// slabMax_ is the size of the largest blocks of T: a page of small objects, 32 of larger ones.
func slabMax_[T any]() int {
	var z T
	return max(32, min(128, 4096/max(int(unsafe.Sizeof(z)), 1)))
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

// cut is a zeroed list of n elements, its room apart from the next one's.
func (s *gslab_[T]) cut(n int) []T {
	if len(s.block)-s.n < n {
		if s.block, s.n = make([]T, max(n, 16, min(2*len(s.block), 256))), 0; !s.open {
			s.open = true
			openSlabs_ = append(openSlabs_, s)
		}
	}
	s.n += n
	return s.block[s.n-n : s.n : s.n]
}

func (s *gslab_[T]) drop_() { *s = gslab_[T]{} }

var openSlabs_ []interface{ drop_() }

// dropSlabs_ is called after each pass and each parsed file. A block with objects of two files
// would keep the first one's trees as long as the second one's, and so on from file to file.
func dropSlabs_() {
	for _, p := range pools_ {
		p.drop_()
	}
	for _, s := range openSlabs_ {
		s.drop_()
	}
	openSlabs_ = openSlabs_[:0]
	// The maps from strings and nodes to objects are in the blocks of the key type, and the idle
	// analysis has the nodes of the last graph in its queue.
	tc_string.pools.maps, tc_string.pools.exts = nil, nil
	tc_Node.pools.maps, tc_Node.pools.exts = nil, nil
	tc_strId.pools.maps, tc_strId.pools.exts = nil, nil
	idleCfa_ = nil
	pbPtrs_ = ptrBlock_{}
	byteStrings_ = slab_[ByteString]{}
	dropFlowSlabs_()
}

// rslab_ is slab_ for an owner that is used again: reset takes all its objects back, zeroed.
type rslab_[T any] struct {
	block  []T
	n      int // objects of block handed out
	blocks [][]T
	used   int // blocks of blocks handed out, block being the last
}

func (s *rslab_[T]) next() *T {
	if s.n == len(s.block) {
		s.more()
	}
	x := &s.block[s.n]
	s.n++
	return x
}

//go:noinline
func (s *rslab_[T]) more() {
	if s.used == len(s.blocks) {
		s.blocks = append(s.blocks, make([]T, min(max(2*len(s.block), 4), 32)))
	}
	s.block, s.n = s.blocks[s.used], 0
	s.used++
}

func (s *rslab_[T]) reset() {
	for _, b := range s.blocks[:s.used] {
		clear(b)
	}
	s.block, s.n, s.used = nil, 0, 0
}
