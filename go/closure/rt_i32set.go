package closure

import "slices"

// i32set_ is a LinkedHashSet<Integer> that is filled, read once in order and reset: its numbers are
// not boxed, and its room serves the next one.
type i32set_ struct {
	list []int32
	seen map[int32]struct{} // of list, once it is longer than i32setScan_
}

const i32setScan_ = 16

func (s *i32set_) add(v int32) {
	if len(s.list) <= i32setScan_ {
		if slices.Contains(s.list, v) {
			return
		}
	} else {
		if len(s.seen) == 0 {
			if s.seen == nil {
				s.seen = make(map[int32]struct{}, 4*i32setScan_)
			}
			for _, x := range s.list {
				s.seen[x] = struct{}{}
			}
		}
		if _, ok := s.seen[v]; ok {
			return
		}
		s.seen[v] = struct{}{}
	}
	s.list = append(s.list, v)
}

// take gives the numbers and leaves the set empty.
func (s *i32set_) take() []int32 {
	if len(s.list) == 0 {
		return nil
	}
	l := append([]int32(nil), s.list...)
	s.list = s.list[:0]
	clear(s.seen)
	return l
}
