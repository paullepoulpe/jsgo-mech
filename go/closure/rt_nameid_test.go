package closure

import (
	"testing"
	"unsafe"
)

func TestIdentifierToken(t *testing.T) {
	if n := unsafe.Sizeof(IdentifierToken{}); n != 24 {
		t.Errorf("an IdentifierToken has %d bytes, want 24", n)
	}
	for _, name := range []string{"a", "goog", "#priv", "\u00e9t\u00e9", "constructor"} {
		x := new_IdentifierToken(SourceRange{}, name)
		if x.getMaybePrivateValue() != name || !x.valueEquals(name) || x.valueEquals(name+"x") || x.toString_impl() != name || x.isPrivateIdentifier() != (name[0] == '#') {
			t.Errorf("%q reads as %q", name, x.getMaybePrivateValue())
		}
		if n := Node_newString_Id_(Token_rhino_NAME, x.nameId_); n.getString() != name || n.getString() != Node_newString_Token_String(Token_rhino_NAME, name).getString() {
			t.Errorf("the node of %q is of %q", name, n.getString())
		}
	}
}

// TestLinkedIdentityHashMap: keys stay in the order they came in, also when put again or with null.
func TestLinkedIdentityHashMap(t *testing.T) {
	m := new_LinkedIdentityHashMap[Node, any]()
	for round := 0; round < 2; round++ {
		for i := 100; i > 0; i-- {
			if old := m.put(Node(i), int32(i)); old != nil {
				t.Fatalf("put of a new key gave %v", old)
			}
		}
		if m.put(Node(50), nil) != any(int32(50)) || m.get(Node(50)) != nil || m.get(Node(101)) != nil {
			t.Fatal("put of null")
		}
		if m.computeIfAbsent(Node(50), func(k Node) any { return int32(7) }) != any(int32(7)) {
			t.Fatal("computeIfAbsent of a key with null")
		}
		m.merge(Node(50), int32(3), func(a, b any) any { return a.(int32) + b.(int32) })
		want := 100
		m.forEach(func(k Node, v any) {
			w := int32(want)
			if want == 50 {
				w = 10
			}
			if k != Node(want) || v != any(w) {
				t.Fatalf("key %d has %v, want key %d with %d", k, v, want, w)
			}
			want--
		})
		if want != 0 {
			t.Fatal("not all keys")
		}
		m.reset_()
	}
}
