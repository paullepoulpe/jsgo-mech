package closure

type slab_[T any] struct {
	block []T
	n     int
}

func (s *slab_[T]) next() *T {
	if s.n == len(s.block) {
		s.block, s.n = make([]T, 4), 0
	}
	s.n++
	return &s.block[s.n-1]
}

func slicePop_(l *[]string) string {
	x := (*l)[len(*l)-1]
	*l = (*l)[:len(*l)-1]
	return x
}

type TList[T any] struct{ items []T }
type TMap[K comparable, V any] struct{ m map[K]V }
type TSet[K comparable] struct{ m map[K]bool }

func initTList_[T any](l *TList[T])                      {}
func initTListN_[T any](l *TList[T], n int32)            {}
func initTMap_[K comparable, V any](m *TMap[K, V])           {}
func initTMapN_[K comparable, V any](m *TMap[K, V], n int32) {}
func initTSet_[K comparable](s *TSet[K])                 {}
func initTSetN_[K comparable](s *TSet[K], n int32)       {}
