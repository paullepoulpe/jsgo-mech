package closure

type I[A comparable] interface {
	value() int
	nexts() []any
	next() I[A]
}

type C[A comparable] struct {
	self_ interface{ value_impl() int }
	list  []*C[A]
}

func (this *C[A]) self() any {
	if this == nil {
		return nil
	}
	return this.self_
}
func (this *C[A]) value() int               { return this.self_.value_impl() }
func (this *C[A]) value_impl() int          { return 1 }
func (this *C[A]) nexts_rListOf_C() []*C[A] { return this.list }
func (this *C[A]) nexts() []any {
	var l []any
	for _, x := range this.list {
		l = append(l, x.self())
	}
	return l
}
func (this *C[A]) next() I[A] { return gcast_I_A[A](this.list[0].self()) }

type C_as[A comparable] interface{ as_C() *C[A] }

func (this *C[A]) as_C() *C[A] { return this }

func to_C[A comparable](v any) *C[A] {
	if v == nil {
		return nil
	}
	return v.(C_as[A]).as_C()
}

// D is a subclass: a D is an I through the C in it, and self() is the D.
type D[A comparable] struct{ C[A] }

func (this *D[A]) value_impl() int { return 2 }

type User struct{ field I[string] }

func (this *User) uses(x I[string], y *C[string], o any) Other {
	print_(x)
	this.field = x
	if x == y.self() || x == nil || x != this.field {
		return Other(x)
	}
	var c *C[string] = to_C[string](x)
	this.field = icast_I_string(c.self())
	this.field = icast_I_string(o)
	c = cast_[*C[string]](x)
	c = cast_[*C[string]](o)
	for e := range elemsBy_(x.nexts(), icast_I_string) {
		print_(e.value())
	}
	o = x.next()
	return x
}

func generic[A comparable](x I[A]) *tconv_[I[A]] {
	for e := range elemsBy_(x.nexts(), gcast_I_A[A]) {
		print_(e)
	}
	return tc_I_A_[A]()
}
