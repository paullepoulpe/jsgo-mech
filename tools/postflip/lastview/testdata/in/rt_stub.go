package closure

type view_[T any] struct{ p *[]T }

func (v *view_[T]) get() []T { return *v.p }

type list_[T any] interface{ get() []T }

func slicePtrViewT_[T any](c any, p *[]T) list_[T] { return &view_[T]{p} }

func SequencedCollection_getLastT_[T any](l list_[T]) T    { return l.get()[len(l.get())-1] }
func SequencedCollection_removeLastT_[T any](l list_[T]) T { return sliceRemoveLast_(l.(*view_[T]).p) }

func sliceGetLast_[T any](s []T) T { return s[len(s)-1] }
func sliceRemoveLast_[T any](p *[]T) T {
	x := (*p)[len(*p)-1]
	*p = (*p)[:len(*p)-1]
	return x
}
