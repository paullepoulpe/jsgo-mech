package closure

import "testing"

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
