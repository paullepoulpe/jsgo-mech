package closure

import "testing"

func TestNameRootAndHash(t *testing.T) {
	for _, s := range []string{"a", "a.b.c", "é.x", "this.y"} {
		id := strId_(strid_(s))
		root := LinkedFlowScope_getRootOfQualifiedName(s)
		if g := strid_str_(uint32(strRootId_(id))); g != root {
			t.Errorf("root of %q = %q, want %q", s, g, root)
		}
		if strHashId_(id) != String_hashCode(s) || hashCodeT_(id) != String_hashCode(s) {
			t.Errorf("hash of %q", s)
		}
	}
}

func TestQualifiedNameIds(t *testing.T) {
	a, b := strid_("qa"), strid_("qb")
	for range 2 {
		if g := strid_str_(qnameOf_(qnameOf_(a, b), a)); g != "qa.qb.qa" {
			t.Errorf("qnameOf_ = %q", g)
		}
	}
}

func TestPMapOfIds(t *testing.T) {
	m := HamtPMap_empty[strId_, *LinkedFlowScope_OverlaySlot]()
	if !m.isEmpty() {
		t.Fatal("the empty map is not empty")
	}
	id := strId_(strid_("pm"))
	slot := new_LinkedFlowScope_OverlaySlot(id, nil)
	n := m.plus_Object_Object(id, slot)
	if n.isEmpty() || n.get(id) != slot || m.reconcile_PMap_Reconciler(m, nil) != m {
		t.Error("a map of one slot")
	}
	n.reconcile_PMap_Reconciler(m, PMap_Reconciler[strId_, *LinkedFlowScope_OverlaySlot](func(k strId_, a, b *LinkedFlowScope_OverlaySlot) *LinkedFlowScope_OverlaySlot {
		if k != id || a != slot || b != nil {
			t.Errorf("merge(%v, %v, %v)", k, a, b)
		}
		return a
	}))
}
