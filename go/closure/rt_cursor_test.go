package closure

import (
	"math/rand"
	"slices"
	"testing"
)

// TestNodePropShortcuts compares the shortcuts of rt_node_props.go with what the lists say.
func TestNodePropShortcuts(t *testing.T) {
	random := rand.New(rand.NewSource(1))
	file := StaticSourceFile(new_SimpleSourceFile("a.js", StaticSourceFile_SourceKind_STRONG))
	props := []*Node_Prop{Node_Prop_IS_IN_CLOSURE_UNAWARE_SUBTREE, Node_Prop_SYNTHETIC, Node_Prop_CONSTANT_VAR_FLAGS, Node_Prop_SIDE_EFFECT_FLAGS, Node_Prop_FREE_CALL, Node_Prop_GOOG_MODULE}
	list := func(n Node) (l []int32) {
		for x := n.propListHead_get_(); x != nil; x = x.next_ {
			l = append(l, int32(x.propType))
			if _, ok := x.real_().(*Node_IntPropListItem); ok {
				l = append(l, x.getIntValue())
			}
		}
		return l
	}
	for i := 0; i < 2000; i++ {
		a, b := IR_name("a"), IR_name("b")
		if random.Intn(3) > 0 {
			a.setStaticSourceFile(file)
			b.setStaticSourceFile(file)
		}
		for k := random.Intn(7); k > 0; k-- {
			p, v := props[random.Intn(len(props))], int32(1+random.Intn(20))
			a.pushIntProp_(p, v)
			b.propListHead_set_(new_Node_IntPropListItem(int8(p.ordinal()), v, b.propListHead_get_()).up_Node_PropListItem())
		}
		la, lb := list(a), list(b)
		if !slices.Equal(la, lb) {
			t.Fatalf("%v, want %v", la, lb)
		}
		last, prev, ok := a.propListTail_()
		var types []int8
		for x := b.propListHead_get_(); x != nil; x = x.next_ {
			types = append(types, x.propType)
		}
		if n := len(types); ok != (n > 0) || n > 0 && last != types[n-1] || n > 1 && prev != types[n-2] || n < 2 && prev != -1 {
			t.Fatalf("the tail of %v is %d, %d, %v", types, last, prev, ok)
		}
		c := IR_name("c")
		c.setStaticSourceFileFrom(a)
		if c.getStaticSourceFile() != a.getStaticSourceFile() || c.getStaticSourceFile() == nil && !c.propListHead_isnull_() {
			t.Fatalf("the source file of %v was not copied: %v", la, list(c))
		}
	}
}

func TestListCursorAndCopies(t *testing.T) {
	set := newTSet_(tc_string)
	for _, s := range []string{"b", "a", "c", "d"} {
		set.Add(s)
	}
	set.Delete("a")
	want := []string{"b", "c", "d"}
	l := immutableListCopyOf_(tc_string, Iterable(set.asSetT()))
	if xs, ok := typedCopy_[string](Iterable(set.asSetT())); !ok || !slices.Equal(xs, want) || !slices.Equal(l.items, want) {
		t.Fatalf("%v, %v and %v, want %v", xs, ok, l.items, want)
	}
	if a, b, c := Iterables_getFirstT_[string](set.asSetT(), "x"), Iterables_getT_[string](set.asSetT(), 1), Iterables_getLastT_[string](l.asIterable()); a != "b" || b != "c" || c != "d" {
		t.Fatalf("%s, %s, %s", a, b, c)
	}
	var got []string
	for c := (listCursor_[string]{l: l}); c.hasNext(); {
		got = append(got, c.next_t())
	}
	if !slices.Equal(got, want) {
		t.Fatalf("%v, want %v", got, want)
	}
}

// TestPropertyMapNames compares the order and the hash of the properties with those of the set of names.
func TestPropertyMapNames(t *testing.T) {
	random := rand.New(rand.NewSource(1))
	for i := 0; i < 200; i++ {
		m := new_PropertyMap_0()
		for k := random.Intn(50); k > 0; k-- {
			name := "p" + istr_(int64(random.Intn(1000)))
			m.putPropertyString(name, Property_createFromKey(Property_Key(new_Property_StringKey(name)), &JSType{}, false, 0))
		}
		var got, want []string
		for p := range elemsT_(m.values()) {
			got = append(got, p.getName())
		}
		h := m.namesHash_()
		for name := range m.propertyNames_().All() {
			want = append(want, name)
		}
		if !slices.Equal(got, want) || h != objhashDyn_(lgBox_(m.propertyNames_().asSetT())) {
			t.Fatalf("%v, want %v", got, want)
		}
	}
}

func TestFeatureSetSame(t *testing.T) {
	es6, es5 := FeatureSet_ES2015, FeatureSet_ES5
	if es6.union(es5) != es6 || es5.without(es6.without(es5)) != es5 || !es6.without(es5).union(es5).equals_FeatureSet(es6) || es6.without(es5).equals_FeatureSet(es6) {
		t.Error("a set of features that changes nothing is not the same one")
	}
}
