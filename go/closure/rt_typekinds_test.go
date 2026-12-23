package closure

import (
	"testing"
	"unsafe"
)

// TestTypeKinds: the kinds of every class are what a type assertion on an object of it says.
func TestTypeKinds(t *testing.T) {
	for class, v := range JSType_nils_ {
		if v == nil {
			continue
		}
		x := &JSType{class_: uint8(class)}
		_, object := v.(ObjectType_as)
		_, value := v.(ValueType_as)
		_, proxy := v.(ProxyObjectType_as)
		_, union := v.(*UnionType)
		if (x.toObjectType() != nil) != object || x.isValueType_() != value || JSType_isNeitherUnionNorProxy(x) != !(proxy || union) {
			t.Errorf("%T: wrong kinds %b", v, JSType_kinds_[class])
		}
		if object && value || !object && proxy {
			t.Errorf("%T: impossible", v)
		}
		if x.const_&JSType_wellFormed_ != 0 {
			t.Errorf("%T: a method has the bit of wellFormed", v)
		}
	}
}

// TestStringKeys: a key is made once for a name, however the name is spelled in memory.
func TestStringKeys(t *testing.T) {
	a, b := new_Property_StringKey("somePropertyName"), new_Property_StringKey(string([]byte("somePropertyName")))
	if a != b || a.string() != "somePropertyName" || new_Property_StringKey("otherName").string() != "otherName" {
		t.Error("keys differ")
	}
}

// TestSetJSType: setting a type that nodes hold counts it as setting it for the first time does.
func TestSetJSType(t *testing.T) {
	x, y := &NumberType{}, &StringType{}
	x.class_, y.class_ = JSType_class_NumberType, JSType_class_StringType
	n, m := IR_name("a"), IR_name("b")
	n.setJSType(x.up_JSType())
	m.setJSType(x.up_JSType())
	m.setJSType(x.up_JSType())
	if n.getJSType() != x.up_JSType() || m.getJSType() != x.up_JSType() {
		t.Fatal("type not read back")
	}
	if refs := htabTab_.ptr(x.htabId_).refs; refs != 2 {
		t.Fatalf("held by 2 nodes, counted %d", refs)
	}
	n.setJSType(y.up_JSType())
	m.setJSType(nil)
	if x.htabId_ != 0 || n.getJSType() != y.up_JSType() || m.getJSType() != nil {
		t.Fatal("not freed")
	}
}

// TestTypeSizes: the sizes of the type objects, of which a compilation keeps many (post-flip).
func TestTypeSizes(t *testing.T) {
	for _, c := range []struct {
		name      string
		size, max uintptr
	}{
		{"JSType", unsafe.Sizeof(JSType{}), 40},
		{"PropertyMap", unsafe.Sizeof(PropertyMap{}), 32},
		{"PrototypeObjectType", unsafe.Sizeof(PrototypeObjectType{}), 128},
		{"FunctionType", unsafe.Sizeof(FunctionType{}), 176},
	} {
		if c.size > c.max {
			t.Errorf("%s has %d bytes, more than %d", c.name, c.size, c.max)
		}
	}
}

// TestNoProperties: maps without a property share the empty one, and none writes to it.
func TestNoProperties(t *testing.T) {
	a, b := new_PropertyMap_0(), new_PropertyMap_0()
	p := &Property{}
	a.putPropertyString("x", p)
	if a.getOwnPropertyString("x") != p || b.getOwnPropertyString("x") != nil || !noProperties_().IsEmpty() {
		t.Error("a property was put in the map that others share")
	}
	if a.getPropertiesCount() != 1 || b.getPropertiesCount() != 0 {
		t.Error("wrong counts")
	}
}
