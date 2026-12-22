package closure

type Stack struct {
	items *[]string
	n     int
}

func (this *Stack) finit_Stack() { this.items = &[]string{} }

func (this *Stack) init_Stack() { this.finit_Stack() }

func new_Stack() *Stack {
	this := Stack_slab_.next()
	this.init_Stack()
	return this
}

var Stack_slab_ slab_[Stack]

func (this *Stack) push(s string) { *this.items = append(*this.items, s) }

func (this *Stack) pop() string { return slicePop_(this.items) }

func (this *Stack) first() string { return (*this.items)[0] }

func (this *Stack) each(f func(string)) {
	for _, x := range *this.items {
		f(x)
	}
}

// Tested for nil: left.
type Lazy struct{ items *[]string }

func (this *Lazy) finit_Lazy() { this.items = &[]string{} }

func (this *Lazy) init_Lazy() { this.finit_Lazy() }

func new_Lazy() *Lazy {
	this := &Lazy{}
	this.init_Lazy()
	return this
}

func (this *Lazy) has() bool { return this.items != nil }

// Given by the caller: left.
type Given struct{ items *[]string }

func (this *Given) finit_Given() {}

func (this *Given) init_Given(items *[]string) {
	this.finit_Given()
	this.items = items
}

func new_Given(items *[]string) *Given {
	this := &Given{}
	this.init_Given(items)
	return this
}
