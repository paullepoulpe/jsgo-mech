package closure

import "iter"

type tlistView_[T any] TList[T]

type TList[T any] struct{ items []T }

func (l *TList[T]) asListT() ListT[T] {
	if l == nil {
		return nil
	}
	return (*tlistView_[T])(l)
}
func (l *TList[T]) size() int32      { return int32(len(l.items)) }
func (l *TList[T]) get(i int32) T    { return l.items[i] }
func (l *TList[T]) add(x T) bool     { l.items = append(l.items, x); return true }
func (l *TList[T]) each() *each_[T]  { return &each_[T]{} }
func (l *TList[T]) All() iter.Seq[T] { return func(func(T) bool) {} }

type ListT[T any] interface {
	size() int32
	get_t(i int32) T
	add_t(x T) bool
	contains(x any) bool
}

func (v *tlistView_[T]) size() int32       { return int32(len(v.items)) }
func (v *tlistView_[T]) get_t(i int32) T   { return v.items[i] }
func (v *tlistView_[T]) add_t(x T) bool    { return (*TList[T])(v).add(x) }
func (v *tlistView_[T]) contains(any) bool { return false }

type each_[T any] struct{ v T }

func (e *each_[T]) next() bool { return false }

func elemsT_[T any](x ListT[T]) iter.Seq[T] { return func(func(T) bool) {} }
func jeachOf_[T any](x ListT[T]) *each_[T]  { return &each_[T]{} }
func other_() ListT[string]                 { return nil }

type TMap[K comparable, V any] struct{ m map[K]V }

func (m *TMap[K, V]) asMapT() MapT[K, V] { return nil }
func (m *TMap[K, V]) Get(k K) V          { return m.m[k] }

type MapT[K comparable, V any] interface{ get_t(k any) V }

func boxT_[T any](v T) any { return v }
