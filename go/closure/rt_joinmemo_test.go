package closure

import "testing"

// TestRememberedJoins: a join is remembered from start to stop, in its own order, and not from one start to the next.
func TestRememberedJoins(t *testing.T) {
	r := &JSTypeRegistry{joinTypes: make([]*JSType, 2<<JSTypeRegistry_JOIN_MEMO_BITS), joinResults: make([]*JSType, 1<<JSTypeRegistry_JOIN_MEMO_BITS), joinEpochs: make([]int32, 1<<JSTypeRegistry_JOIN_MEMO_BITS)}
	a, b, u := &JSType{}, &JSType{}, &JSType{}
	put := func() {
		i := JSTypeRegistry_joinIndex(a, b)
		r.joinTypes[2*i], r.joinTypes[2*i+1], r.joinResults[i], r.joinEpochs[i] = a, b, u, r.joinEpoch
	}
	put()
	if r.getRememberedJoin(a, b) != nil {
		t.Error("remembered before start")
	}
	r.startRememberingJoins()
	if r.getRememberedJoin(a, b) != nil {
		t.Error("remembered from an earlier epoch")
	}
	put()
	if r.getRememberedJoin(a, b) != u || r.getRememberedJoin(b, a) != nil {
		t.Error("not remembered, or for the other order")
	}
	r.stopRememberingJoins()
	if r.getRememberedJoin(a, b) != nil {
		t.Error("remembered after stop")
	}
}
