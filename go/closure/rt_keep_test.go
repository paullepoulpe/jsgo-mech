package closure

import (
	"runtime"
	"testing"
)

// TestSharedEmptiesKeepNothing makes the collections that live as long as the program in the middle of
// a block of others, and sees that the others are collected all the same.
func TestSharedEmptiesKeepNothing(t *testing.T) {
	c := &tconv_[*int]{box: func(x *int) any { return x }, unbox: func(x any) *int { return x.(*int) }}
	c.pools.on = true
	collected := make(chan bool, 1)
	func() {
		x := new(int)
		runtime.SetFinalizer(x, func(*int) { collected <- true })
		s := newTSet_(c)
		s.Put(x, struct{}{})
		l := newTList_(c)
		l.items = append(l.items, x)
	}()
	set, list := tsetEmptyImm_(c), tlistEmptyImm_(c)
	c.pools.drop_()
	for i := 0; i < 3 && len(collected) == 0; i++ {
		runtime.GC()
		runtime.Gosched()
	}
	if len(collected) == 0 {
		t.Error("an empty collection keeps the element of another one alive")
	}
	runtime.KeepAlive(set)
	runtime.KeepAlive(list)
}
