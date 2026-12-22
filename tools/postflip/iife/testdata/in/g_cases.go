package closure

type C struct{ f int }

func Return(a bool, x, y int) int {
	return func() int {
		if a {
			return x
		}
		return y
	}()
}

func ReturnDeclares(a int) int {
	if a > 0 {
		return func() int {
			b := a * 2
			return b
		}()
	}
	return func() int {
		a := a + 1
		return a
	}()
}

func Var(k int) int {
	var x int = func() int {
		switch k {
		case 1:
			return 10
		case 2:
			if k > 1 {
				return 20
			}
			return 21
		default:
			panic("k")
		}
	}()
	return x
}

func (this *C) Assign(a, b bool) int {
	this.f = func() int {
		if a {
			return 1
		} else if b {
			return 2
		} else {
			return func() int {
				if a == b {
					return 3
				}
				return 4
			}()
		}
	}()
	y := 0
	y = func() int {
		t := this.f
		if t > y {
			return t
		}
		return -y
	}()
	return y
}

func Define(a bool) int {
	x := func() int {
		if a {
			return 1
		}
		return 2
	}()
	return x
}

func Early(k int) int {
	x := func() int {
		for i := 0; i < k; i++ {
			if i*i > k {
				return i
			}
		}
		return 0
	}()
	return x
}

func Defers(f func()) int {
	return func() int {
		defer f()
		return 1
	}()
}

func Captured(a bool) func() int {
	x := func() int {
		if a {
			return 1
		}
		return 2
	}()
	return func() int { return x }
}

func Shadow(x int) int {
	{
		var x int = func() int { return x + 1 }()
		return x
	}
}

func Args(a int) int {
	return func(b int) int { return b }(a)
}

func Wider(a int) any {
	return func() int { return a }()
}

func Nested(a, b any, k int) int {
	x := 0
	x = func() int {
		if k > 0 {
			if k > 1 {
				return 1
			}
			k++
			return k
		}
		switch v := a.(type) {
		case int, string:
			if v == b {
				return 2
			}
			return 3
		default:
			if b == nil {
				return 4
			}
			return 5
		}
	}()
	return x
}
