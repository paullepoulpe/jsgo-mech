package closure

type Base_I interface {
	isUnion_impl() bool
	toUnion_impl() *Union
	isRare_impl() bool
	isAsked_impl(o *Base) bool
}

type Base struct {
	self_ Base_I
}

func (this *Base) isUnion() bool { return this.self_.isUnion_impl() }
func (this *Base) toUnion() *Union {
	return this.self_.toUnion_impl()
}

// Most classes answer with something else: left.
func (this *Base) isRare() bool {
	return this.self_.isRare_impl()
}

// No constant in the base class: left.
func (this *Base) isAsked(o *Base) bool {
	return this.self_.isAsked_impl(o)
}

func (this *Base) isUnion_impl() bool        { return false }
func (this *Base) toUnion_impl() *Union      { return nil }
func (this *Base) isRare_impl() bool         { return false }
func (this *Base) isAsked_impl(o *Base) bool { return o == this }

func (this *Union) isUnion_impl() bool   { return true }
func (this *Union) toUnion_impl() *Union { return this }
func (this *Union) isRare_impl() bool    { return this.n > 1 }

func new_Union() *Union {
	this := &Union{}
	this.self_ = this
	return this
}

// Proxy asks another object; Leaf inherits from it but answers itself.
type Proxy struct {
	Base
	to *Base
}

func (this *Proxy) isUnion_impl() bool { return this.to.isUnion() }
func (this *Proxy) isRare_impl() bool  { return this.to.isRare() }

func new_Proxy(to *Base) *Proxy {
	this := &Proxy{}
	this.self_ = this
	this.to = to
	return this
}

type Leaf struct{ Proxy }

func (this *Leaf) isUnion_impl() bool { return bool(false) }

func place_new_Leaf(this *Leaf) *Leaf {
	this.self_ = this
	return this
}

type Plain struct{ Base }

func new_Plain() *Plain {
	this := &Plain{}
	this.self_ = this
	return this
}
