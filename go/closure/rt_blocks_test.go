package closure

import (
	"bytes"
	"compress/gzip"
	"strings"
	"testing"
	"unicode/utf16"
	"unsafe"
)

// Arrays from one block never share an element, also when one outgrows its place.
func TestPtrBlock(t *testing.T) {
	var b ptrBlock_
	x := new(int)
	all := [][]unsafe.Pointer{}
	for i := 0; i < 400; i++ {
		s := b.take(2 + i%15)
		if len(s) != cap(s) {
			t.Fatal("room beyond the end")
		}
		for _, p := range s {
			if p != nil {
				t.Fatal("not empty")
			}
		}
		for k := range s {
			s[k] = unsafe.Pointer(x)
		}
		all = append(all, append(s, nil))
	}
	for i, s := range all {
		if len(s) != 3+i%15 || s[len(s)-1] != nil || s[len(s)-2] != unsafe.Pointer(x) {
			t.Fatal("overwritten", i)
		}
	}
}

// A key made again for the same bytes is the same; one for other bytes is equal, and hashes alike.
func TestStringKeyReuse(t *testing.T) {
	s := strings.Repeat("ab", 20)
	k := new_Property_StringKey(s)
	if new_Property_StringKey(s) != k {
		t.Error("not reused")
	}
	if p := new_Property_StringKey(s[:10]); p == k || p.string() != s[:10] {
		t.Error("prefix confused with the string")
	}
	c := new_Property_StringKey(strings.Clone(s))
	if !c.equals(k) || c.hashCode() != k.hashCode() {
		t.Error("equal keys differ")
	}
	if new_Property_StringKey("").string() != "" {
		t.Error("empty")
	}
}

// Copies, bulk puts and forEach of typed maps, at the sizes where the storage changes.
func TestMapStorage(t *testing.T) {
	ints := &tconv_[int32]{box: func(v int32) any { return v }, unbox: func(v any) int32 { return v.(int32) }}
	for _, n := range []int{0, 1, 4, 5, 8, 9, 40} {
		m := newTMap_(tc_string, ints)
		for i := 0; i < n+2; i++ {
			m.Put(strings.Repeat("k", i+1), int32(i))
		}
		m.Delete("k") // the first and a later one: removed entries are not copied
		m.Delete("kk")
		c := tmapCopy_(m.kc, m.vc, m)
		v := newTMap_(m.kc, m.vc)
		v.asMapT().putAll(m.asMapT())
		sum, keys := int32(0), 0
		Map_forEachT_[string, int32](m.asMapT(), func(k string, x int32) { sum += x; keys += len(k) })
		for _, o := range []*TMap[string, int32]{c, v} {
			if int(o.Len()) != n {
				t.Fatal(n, "entries, copied", o.Len())
			}
			for i := 2; i < n+2; i++ {
				if o.Get(strings.Repeat("k", i+1)) != int32(i) {
					t.Fatal(n, "wrong value at", i)
				}
			}
			o.Put("new", 7)
			if m.Has("new") {
				t.Fatal("the copy shares its storage")
			}
		}
		if want := n * (n + 3) / 2; int(sum) != want || keys != want+n {
			t.Fatal(n, "forEach saw", sum, keys)
		}
	}
}

func TestStrBuilderCap(t *testing.T) {
	for _, n := range []int32{-1, 0, 1, 32, 33, 64, 65, 128, 129, 256, 257} {
		b := strBuilderCap_(n)
		for i := 0; i < 300; i++ {
			b.append("x")
		}
		if b.toString() != strings.Repeat("x", 300) {
			t.Error(n)
		}
	}
}

func TestSortByStrings(t *testing.T) {
	xs := []string{"b2x", "a9y", "b1z", "a9a", "b2a"} // the first two characters are the keys
	sortByStrings_(xs, func(s string) string { return s[:1] }, func(s string) string { return s[1:2] })
	if got := strings.Join(xs, " "); got != "a9y a9a b1z b2x b2a" {
		t.Error(got)
	}
}

func TestConcatIter(t *testing.T) {
	strs := tcT_[string]()
	lists := newTMap_(tc_string, tcT_[ListT[string]]())
	for i, l := range [][]string{{"x"}, {}, {"a", "b"}, {}, {"y"}, {"c"}, {}} {
		x := newTList_(strs)
		x.items = l
		lists.Put(string(rune('0'+i)), x.asListT())
	}
	lists.Delete("0")
	lists.Delete("4")
	got := ""
	it := &concatIter_[string, string]{m: lists}
	for it.hasNext() {
		got += it.next().(string)
	}
	if got != "abc" {
		t.Error(got)
	}
}

func TestBitSetWords(t *testing.T) {
	for _, n := range []int32{0, 1, 64, 128, 129, 1000} {
		b := new_BitSet_int(n)
		b.set(n)
		c := b.clone().(*BitSet)
		c.set(n + 300)
		if !c.get(n) || b.get(n+300) || !b.get(n) {
			t.Error(n)
		}
	}
}

func TestInternerAndGunzip(t *testing.T) {
	in := Interners_newWeakInterner()
	a := Interner_intern_s(in, strings.Repeat("a", 3))
	if b := in.intern(strings.Repeat("a", 3)).(string); b != a || unsafe.StringData(a) != unsafe.StringData(Interner_intern_s(in, "aaa")) {
		t.Error("one string, two samples")
	}
	if in.intern(int32(5)) != any(int32(5)) {
		t.Error("not a string")
	}
	for _, n := range []int{0, 1, 100, 1 << 20} {
		var z bytes.Buffer
		w := gzip.NewWriter(&z)
		w.Write(bytes.Repeat([]byte("x"), n))
		w.Close()
		for _, tail := range []string{"", "\x00\x00\x00\x00", "\xff\xff\xff\xff"} { // bytes after the member spoil the hint only
			got := Io_gunzip(i8_(append(bytes.Clone(z.Bytes()), tail...)))
			if got.isErr() || len(got.get()) != n {
				t.Error(n, len(tail), "wrong content")
			}
		}
	}
	if !Io_gunzip(i8_([]byte("no gzip"))).isErr() {
		t.Error("no error")
	}
}

func TestQualifiedNames(t *testing.T) {
	name := func(n Node, props ...string) Node {
		for _, p := range props {
			n = IR_getprop_Node_String(n, p)
		}
		return n
	}
	for want, n := range map[string]Node{
		"a.b.c.\u00e9": name(IR_name("a"), "b", "c", "\u00e9"),
		"this.x":       name(IR_thisNode(), "x"),
		"a":            IR_name("a"),
		"":             name(IR_number(1), "x", "y"),
	} {
		if got := n.getQualifiedName(); got != want {
			t.Errorf("%q, want %q", got, want)
		}
	}
}

func TestSameStr(t *testing.T) {
	long := strings.Repeat("x", 300)
	for _, s := range []string{"", "a", "goog.foo.Bar", "é", long} {
		if g := sameStr_([]byte(s)); g != s {
			t.Errorf("sameStr_(%q) = %q", s, g)
		}
		if g := new_String(utf16.Encode([]rune(s))); g != s {
			t.Errorf("new_String of %q = %q", s, g)
		}
	}
	a := joinStr_("goog", ".", "foo")
	b := joinStr_("goog.foo", ".", "Bar") // the room serves again: a keeps its bytes
	if a != "goog.foo" || b != "goog.foo.Bar" || joinStr_("", ".", "") != "." {
		t.Errorf("joinStr_: %q, %q", a, b)
	}
	if n := testing.AllocsPerRun(100, func() { joinStr_("goog", ".", "foo") }); n != 0 {
		t.Errorf("joinStr_ of a recent string: %v allocations", n)
	}
}

// A set kept between calls is empty again, in either mode; a list's cursor needs no heap.
func TestReuse(t *testing.T) {
	s := newTSortedSet_(tc_string)
	for _, round := range [][]string{{"b", "a", "c"}, {"z"}, {}, {"d", "a"}} {
		for _, x := range round {
			s.Add(x)
		}
		if int(s.Len()) != len(round) || s.Has("b") != (len(round) == 3) {
			t.Errorf("%v: %d elements", round, s.Len())
		}
		s.Clear()
	}
	l := newTList_(tc_string)
	l.add("a")
	l.add("b")
	n := 0
	if a := testing.AllocsPerRun(100, func() {
		for it := l.cursor(); it.hasNext(); {
			n += len(it.next_t())
		}
	}); a != 0 || n != 202 {
		t.Errorf("cursor: %v allocations, %d", a, n)
	}
	m := new_LinkedIdentityHashMap[Node, any]()
	for i := 1; i <= 40; i++ { // beyond the first room
		m.put(Node(i), int32(i))
	}
	for i := 1; i <= 40; i++ {
		if m.get(Node(i)) != any(int32(i)) {
			t.Errorf("get(%d) = %v", i, m.get(Node(i)))
		}
	}
}

func TestCanonicalizePath(t *testing.T) {
	for _, c := range [][2]string{{"", ""}, {"/", ""}, {"//", ""}, {"a", "a"}, {"a/b", "a/b"}, {"a/", "a"}, {"./a", "a"}, {"a/./b", "a/b"},
		{"a/../b", "b"}, {"../a", "../a"}, {"../../a/../b", "../../b"}, {"/a/b", "/a/b"}, {"/../a", "/a"}, {"/a/..", "/"}, {"a//b", "a//b"}} {
		if g := ModuleNames_canonicalizePath(c[0]); g != c[1] {
			t.Errorf("%q gives %q, want %q", c[0], g, c[1])
		}
	}
}

func TestSplitSlash(t *testing.T) {
	p := Pattern_compile("/")
	for _, s := range []string{"", "/", "//", "a", "a/b", "/a//b/", "a/", "a//", "//a"} {
		if g, w := splitSlash_(s), p.split(s); strings.Join(g, "|") != strings.Join(w, "|") || len(g) != len(w) {
			t.Errorf("splitSlash_(%q) = %q, want %q", s, g, w)
		}
	}
}

func TestJSDocProps(t *testing.T) {
	ps := []*JSDocInfo_Property{{bit: 7}, {bit: 2}, {bit: 5}, {bit: 1}, {bit: 9}, {bit: 3}}
	m := newJSDocProps_()
	for _, p := range ps {
		m.Put(p, p.bit)
	}
	m.Delete(ps[2])
	if old := m.PutIfAbsent(ps[1], int32(0)); old != any(int32(2)) {
		t.Errorf("PutIfAbsent gave %v", old)
	}
	last := int32(0)
	for i, p := range m.keys {
		if p.bit <= last || m.vals[i] != any(p.bit) || p == ps[2] {
			t.Errorf("entry %d: %d: %v after %d", i, p.bit, m.vals[i], last)
		}
		last = p.bit
	}
	if m.Len() != 5 || m.Has(ps[2]) || !m.Has(ps[4]) {
		t.Errorf("%d entries", m.Len())
	}
}
