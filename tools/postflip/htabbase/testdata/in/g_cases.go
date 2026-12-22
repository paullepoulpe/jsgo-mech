package closure

type X struct{ n int }

func (this *X) as_X() *X { return this }

type X_as interface{ as_X() *X }

func is_X(v any) bool { _, ok := v.(X_as); return ok }
func to_X(v any) *X   { return v.(X_as).as_X() }

type cols struct{ f uint32 }
type N struct{ c *cols }

func (this N) cs_() *cols   { return this.c }
func (this N) f_set_(v any) { htab_set_(&this.cs_().f, v, is_X(v)) }
func (this N) f_get_() any  { return htab_get_(this.cs_().f) }

func (this N) Guarded() *X {
	if !(this.cs_().f&1 != 0) {
		return nil
	}
	return to_X(this.f_get_())
}

func (this N) Unguarded() *X { return to_X(this.f_get_()) }

func (this N) Between(o any) *X {
	if !(this.cs_().f&1 != 0) {
		return nil
	}
	this.f_set_(o)
	return to_X(this.f_get_())
}

func (this N) OtherRecv(that N) *X {
	if !(that.cs_().f&1 != 0) {
		return nil
	}
	return to_X(this.f_get_())
}
