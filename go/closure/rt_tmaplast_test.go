package closure

import "testing"

// Removing the last entry of a small map leaves no gap; any other removal marks the position. Either
// way order, lookup and iteration stay those of LinkedHashMap.
func TestTMapRemoveLast(t *testing.T) {
	m := newTMap_[string, string](tc_string, tc_string)
	for _, k := range []string{"a", "b", "c"} {
		m.Put(k, k+k)
	}
	if m.Delete("c") != "cc" || m.x != nil || m.Len() != 2 || m.Has("c") {
		t.Fatal("last entry")
	}
	m.Put("d", "dd")
	if m.Delete("a") != "aa" || m.x == nil {
		t.Fatal("first entry")
	}
	m.Put("a", "a2")
	var got string
	for k, v := range m.All() {
		got += k + "=" + v + " "
	}
	if got != "b=bb d=dd a=a2 " || m.Get("a") != "a2" {
		t.Fatal(got)
	}
	for k := range m.All() {
		m.Delete(k)
	}
	if !m.IsEmpty() {
		t.Fatal("not empty")
	}
	for i := range 40 { // with an index
		m.Put(string(rune('A'+i)), "x")
	}
	m.Delete(string(rune('A' + 39)))
	if m.Has(string(rune('A'+39))) || m.Len() != 39 {
		t.Fatal("indexed")
	}
}
