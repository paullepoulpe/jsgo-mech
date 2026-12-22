package closure

type Base struct {
	self_ any
	n     int
}

func (this *Base) init_Base(n int) { this.n = n }

type C struct {
	Base
	s string
}

func new_C(n int, s string) *C {
	this := &C{}
	this.self_ = this
	this.init_C(n, s)
	return this
}

func (this *C) init_C(n int, s string) {
	this.Base.init_Base(n)
	this.s = s
}

var count int

type D struct{ n int }

func new_D(n int) *D {
	this := &D{}
	this.n = count
	return this
}

func use(x any) {}

func Moved(n int, ok bool) {
	var v *C = new_C(n, "a")
	if ok {
		use(v)
	}
}

func UsedAfter(n int, ok bool) *C {
	var v *C = new_C(n, "a")
	if ok {
		use(v)
	}
	return v
}

func HasElse(n int, ok bool) {
	var v *C = new_C(n, "a")
	if ok {
		use(v)
	} else {
		use(nil)
	}
}

func CondSets(n int) {
	var v *C = new_C(n, "a")
	if func() bool { n = 2; return true }() {
		use(v)
	}
}

func Reads(n int, ok bool) {
	var v *D = new_D(n)
	if ok {
		use(v)
	}
}

func f() int { count++; return count }

func Calls(ok bool) {
	var v *C = new_C(f(), "a")
	if ok {
		use(v)
	}
}
