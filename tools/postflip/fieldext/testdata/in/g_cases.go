package closure

const nullstr_ = "\x00null"

type T struct{ x int32 }

type List struct{ items []int32 }

var empty_ = &List{}

func emptyList_() *List { return empty_ }

type C struct {
	a    int32
	rare *T
	n    int32 // counts
	// name is documented.
	name string
	b    bool // kept
}

func (this *C) finit_C() {
	this.rare = nil
	this.n = 0
	this.name = nullstr_
}

func new_C(name string) *C {
	this := &C{}
	this.finit_C()
	if name != "" {
		this.name = name
	}
	return this
}

func (this *C) getRare() *T {
	if this.rare == nil {
		this.rare = &T{x: this.n}
	}
	return this.rare
}

func (this *C) count() int32 {
	this.n++
	this.n += 2
	p := &this.n
	*p = *p + 1
	return this.n
}

// D contains a C.
type D struct {
	C
	c int32
}

func (this *D) m(o *D) int32 { return this.n + o.C.rare.x + this.getRare().x }

type E struct {
	list *List
	k    int32
	id   string
}

func (this *E) zero_E() {
	this.id = nullstr_
}

func new_E() *E {
	this := &E{}
	this.zero_E()
	this.id = ""
	this.list = emptyList_()
	return this
}

func (this *E) set(l *List) { this.list = l }

func (this *E) size() int { return len(this.list.items) }
