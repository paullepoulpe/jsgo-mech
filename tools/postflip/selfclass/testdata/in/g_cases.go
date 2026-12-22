package closure

type Base struct {
	self_ Base_I
	a     int32
	b     int32 // the last one
}

// Base_I is what the dispatchers call.
type Base_I interface {
	name_impl() string
}

func (this *Base) self() any {
	if this == nil {
		return nil
	}
	return this.self_
}

func (this *Base) name() string { return this.self_.name_impl() }

func (this *Base) name_impl() string { return "base" }

type Mid struct {
	Base
	m int32
}

func new_Mid() *Mid {
	this := &Mid{}
	this.self_ = this
	return this
}

func (this *Mid) name_impl() string { return "mid" }

type Leaf struct {
	Mid
	l string
}

func new_Leaf() *Leaf {
	this := &Leaf{}
	this.self_ = this
	return this
}

func (this *Leaf) name_impl() string { return "leaf" }

// name: an object that is exactly a Mid calls its name_impl directly; others dispatch.
func (this *Mid) name() string {
	if p, _ := this.self_.(*Mid); p == this {
		return this.name_impl()
	}
	return this.self_.name_impl()
}

func kind(x *Base) int {
	switch x.self_.(type) {
	case *Leaf:
		return 2
	}
	if l, ok := x.self_.(*Leaf); ok { // the value is used
		return len(l.l)
	}
	return 0
}

// Other has a self_ too, which stays.
type Other struct {
	self_ any
	n     int
}

func new_Other() *Other {
	this := &Other{}
	this.self_ = this
	return this
}
