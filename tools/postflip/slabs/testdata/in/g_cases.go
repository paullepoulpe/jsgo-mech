package closure

type Item struct {
	self_ any
	n     int
}

func new_Item(n int) *Item {
	this := &Item{}
	this.self_ = this
	this.n = n
	return this
}

func new_Item_0() *Item {
	this := &Item{}
	this.self_ = this
	return this
}

type Other struct{ n int }

func new_Other(n int) *Other {
	this := &Other{}
	this.n = n
	return this
}

type Plain struct{ n int }

func new_Plain(n int) *Plain {
	this := &Plain{}
	this.n = n
	return this
}

type Lit struct{ n int }

func new_Lit(n int) *Lit { return &Lit{n: n} }

type Box[K comparable, V any] struct {
	last *Box_Entry[K, V]
}

type Box_Entry[K comparable, V any] struct {
	k K
	v V
}

func new_Box_Entry[K comparable, V any](k K, v V) *Box_Entry[K, V] {
	this := &Box_Entry[K, V]{}
	this.k = k
	this.v = v
	return this
}

func (this *Box[K, V]) put(k K, v V) {
	this.last = new_Box_Entry[K, V](k, v)
}

func free[K comparable, V any](k K, v V) *Box_Entry[K, V] { return new_Box_Entry[K, V](k, v) }

type Copied[K comparable] struct{ e *Box_Entry[K, K] }

func (this *Copied[K]) put(k K) { this.e = new_Box_Entry[K, K](k, k) }

func dup(c *Copied[int]) Copied[int] { return *c }

// a pass that keeps its records until its end
type Pass struct {
	all []*Pass_Record
}

type Pass_Record struct {
	outer_ *Pass
	n      int
}

func new_Pass_Record(outer_ *Pass, n int) *Pass_Record {
	this := &Pass_Record{}
	this.outer_ = outer_
	this.n = n
	return this
}

func (this *Pass) add(n int) { this.all = append(this.all, new_Pass_Record(this, n)) }
