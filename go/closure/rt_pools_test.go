package closure

import (
	"fmt"
	"testing"
)

// TestPooledCollections fills collections made next to each other: none writes into another.
func TestPooledCollections(t *testing.T) {
	var lists []*TList[string]
	var sets []*TSet[string]
	var maps []*TMap[string, string]
	var other []*TMap[string, Node]
	for i := 0; i < 200; i++ {
		lists = append(lists, newTListN_(tc_string, int32(i%11)), newTList_(tc_string))
		sets = append(sets, newTSet_(tc_string))
		maps = append(maps, newTMapN_(tc_string, tc_string, int32(i%6)))
		other = append(other, newTMap_(tc_string, tc_Node))
	}
	for k := 0; k < 12; k++ {
		for i, l := range lists {
			l.add(fmt.Sprint(i, k))
		}
		for i := range sets {
			sets[i].Add(fmt.Sprint(i, k))
			maps[i].Put(fmt.Sprint(i, k), fmt.Sprint(k, i))
			other[i].Put(fmt.Sprint(i, k), Node(i+k))
		}
	}
	for i, l := range lists {
		for k := 0; k < 12; k++ {
			if l.get(int32(k)) != fmt.Sprint(i, k) {
				t.Fatalf("list %d: %v", i, l.items)
			}
		}
	}
	for i := range sets {
		for k := 0; k < 12; k++ {
			if key := fmt.Sprint(i, k); !sets[i].Has(key) || maps[i].Get(key) != fmt.Sprint(k, i) || other[i].Get(key) != Node(i+k) {
				t.Fatalf("set or map %d has not %s", i, key)
			}
		}
		if sets[i].live != 12 || maps[i].live != 12 {
			t.Fatalf("sizes of %d", i)
		}
	}
}

// TestBuilderTrim builds lists whose builders give back the room they did not use, and goes on
// adding to a builder that has built.
func TestBuilderTrim(t *testing.T) {
	var made []*ImmutableList[string]
	var want []string
	for i := 0; i < 300; i++ {
		b := immutableListBuilder_(tc_string)
		for k := 0; k < i%7; k++ {
			b.add(fmt.Sprint(i, k))
		}
		l := b.build()
		made, want = append(made, l), append(want, fmt.Sprint(l.items))
		if i%3 == 0 {
			b.add("more")
			m := b.build()
			made, want = append(made, m), append(want, fmt.Sprint(m.items))
			if m.size() != l.size()+1 {
				t.Fatalf("built again: %v after %v", m.items, l.items)
			}
		}
	}
	for i, l := range made {
		if fmt.Sprint(l.items) != want[i] {
			t.Fatalf("list %d is now %v, was %s", i, l.items, want[i])
		}
	}
}

func TestStrbox(t *testing.T) {
	var a []any
	for i := 0; i < 100; i++ {
		a = append(a, strobj_(fmt.Sprint(i)))
	}
	for i, x := range a {
		if s, ok := x.(string); !ok || s != fmt.Sprint(i) || x != any(s) {
			t.Fatalf("%d: %v", i, x)
		}
	}
	if strobj_(nullstr_) != nil || strobj_("") != any("") {
		t.Fatal("null or the empty string")
	}
	if n := testing.AllocsPerRun(320, func() { a[0] = strobj_("x") }); n != 0 {
		t.Fatal(n, "allocations")
	}
}

func TestConcatLists(t *testing.T) {
	a, b, e := immutableListOf_(tc_string, "a"), immutableListOf_(tc_string, "b", "c"), tlistEmptyImm_(tc_string)
	if tlistConcat_(tc_string, a, e) != a || tlistConcat_(tc_string, e, b) != b || fmt.Sprint(tlistConcat_(tc_string, a, b).items) != "[a b c]" {
		t.Fatal("concat")
	}
}

func TestByteOutput(t *testing.T) {
	a, b := Wtf8_encodeToWtf8("one"), Wtf8_encodeToWtf8("zwei\u00e4")
	if string(a.b_) != "one" || string(b.b_) != "zwei\u00e4" || Wtf8_encodeToWtf8("") != ByteString_EMPTY {
		t.Fatalf("%q %q", a.b_, b.b_)
	}
}

func TestReplaceAndNames(t *testing.T) {
	r := &strBlocks_{}
	a, b := r.of([]byte("ab")), r.ofCodePoints([]int32{'c', 0x1F600})
	if a != "ab" || b != "c\U0001F600" || r.of(nil) != "" {
		t.Fatalf("%q %q", a, b)
	}
}

func TestDropSlabs(t *testing.T) {
	type node struct{ next *node }
	var s gslab_[node]
	a, b := s.next(), s.next()
	a.next = b
	dropSlabs_()
	if s.block != nil || s.open || len(openSlabs_) != 0 {
		t.Fatal("not dropped")
	}
	if c := s.next(); c == a || c == b || c.next != nil || !s.open || a.next != b {
		t.Fatal("an object handed out twice")
	}
	dropSlabs_()
}
