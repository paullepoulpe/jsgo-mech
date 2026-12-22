package closure

import "iter"

type Other interface{ value() int }

type tconv_[T any] struct{ unbox func(any) T }

func cast_[T any](v any) T {
	if v == nil {
		var z T
		return z
	}
	return v.(T)
}

func regGoEquals_(xs ...any) {}

func print_(v any) {}

func elemsBy_[T any](c []any, f func(any) T) iter.Seq[T] {
	return func(yield func(T) bool) {
		for _, x := range c {
			if !yield(f(x)) {
				return
			}
		}
	}
}

func elemsT_[T any](c []T) iter.Seq[T] {
	return func(yield func(T) bool) {
		for _, x := range c {
			if !yield(x) {
				return
			}
		}
	}
}
