package closure

import "unsafe"

// What a type is, by its class (JSType.class_, post-flip step selfclass): `instanceof` for the
// abstract classes among them, without asking an interface for its methods.
const (
	JSType_kindObject_ uint8 = 1 << iota // ObjectType
	JSType_kindProxy_                    // ProxyObjectType
	JSType_kindUnion_                    // UnionType
	JSType_kindValue_                    // ValueType
)

var JSType_kinds_ = func() (kinds [256]uint8) {
	for class, v := range JSType_nils_ {
		if v == nil {
			continue
		}
		if _, ok := v.(ObjectType_as); ok {
			kinds[class] |= JSType_kindObject_
		}
		if _, ok := v.(ProxyObjectType_as); ok {
			kinds[class] |= JSType_kindProxy_
		}
		if _, ok := v.(*UnionType); ok {
			kinds[class] |= JSType_kindUnion_
		}
		if _, ok := v.(ValueType_as); ok {
			kinds[class] |= JSType_kindValue_
		}
	}
	return kinds
}()

// JSType_wellFormed_ is a bit of JSType.const_ that no method has: expectWellFormedTemplatizedType
// found the type well formed (a set of types in the Java).
const JSType_wellFormed_ uint64 = 1 << 63

// JSType_asObjectType_ is the ObjectType of a type whose class is one: it starts with it.
func JSType_asObjectType_(t *JSType) *ObjectType { return (*ObjectType)(unsafe.Pointer(t)) }

func (this *JSType) isValueType_() bool { return JSType_kinds_[this.class_]&JSType_kindValue_ != 0 }
