package closure

type Part struct {
	self_ any
	n     int
}

func new_Part(n int) *Part {
	this := &Part{}
	this.self_ = this
	this.init_Part(n)
	return this
}

func (this *Part) init_Part(n int) { this.n = n }
func (this *Part) get() int        { return this.n }

// Keeps: part becomes a field held by value.
type Keeps struct {
	self_ any
	part  *Part
}

func new_Keeps() *Keeps {
	this := &Keeps{}
	this.self_ = this
	this.zero_Keeps()
	this.init_Keeps()
	return this
}

func (this *Keeps) zero_Keeps() {}
func (this *Keeps) init_Keeps() { this.finit_Keeps() }

func (this *Keeps) finit_Keeps() { this.part = new_Part(1) }
func (this *Keeps) read() int    { return this.part.get() }
func (this *Keeps) give() *Part  { return this.part }

// Twice: assigned again.
type Twice struct {
	self_ any
	part  *Part
}

func new_Twice() *Twice {
	this := &Twice{}
	this.self_ = this
	this.zero_Twice()
	this.init_Twice()
	return this
}

func (this *Twice) zero_Twice() {}
func (this *Twice) init_Twice() { this.finit_Twice() }

func (this *Twice) finit_Twice() { this.part = new_Part(1) }
func (this *Twice) again()       { this.part = new_Part(2) }

// Self: a class that would hold itself by value.
type Self struct {
	self_ any
	next  *Self
}

func new_Self() *Self {
	this := &Self{}
	this.self_ = this
	this.zero_Self()
	this.init_Self()
	return this
}

func (this *Self) zero_Self() {}
func (this *Self) init_Self() { this.finit_Self() }

func (this *Self) finit_Self() { this.next = new_Self() }

// Compared: with another object.
type Compared struct {
	self_ any
	part  *Part
}

func new_Compared() *Compared {
	this := &Compared{}
	this.self_ = this
	this.zero_Compared()
	this.init_Compared()
	return this
}

func (this *Compared) zero_Compared() {}
func (this *Compared) init_Compared() { this.finit_Compared() }

func (this *Compared) finit_Compared()   { this.part = new_Part(1) }
func (this *Compared) same(o *Part) bool { return this.part == o }

// OtherShape: its constructor does not make the object first.
type Odd struct{ n int }

func new_Odd() *Odd { return &Odd{n: 1} }

type OtherShape struct {
	self_ any
	odd   *Odd
}

func new_OtherShape() *OtherShape {
	this := &OtherShape{}
	this.self_ = this
	this.zero_OtherShape()
	this.init_OtherShape()
	return this
}

func (this *OtherShape) zero_OtherShape() {}
func (this *OtherShape) init_OtherShape() { this.finit_OtherShape() }

func (this *OtherShape) finit_OtherShape() { this.odd = new_Odd() }
