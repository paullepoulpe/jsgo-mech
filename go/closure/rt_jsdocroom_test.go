package closure

import "testing"

func TestJsdocRoom(t *testing.T) {
	r := &jsdocRoom_{}
	first := r.newStream("a @b", 1, 2)
	first.getJsDocToken()
	s := r.newStream("cd", 3, 4)
	if k := s.getJsDocToken(); k != JsDocToken_STRING || s.getString() != "cd" {
		t.Errorf("token %v %q", k, s.getString())
	}
	r.builder.props_().Put(JSDocInfo_LICENSE.JSDocInfo_Property, strobj_("x"))
	r.builder.populated = true
	props := r.builder.props
	r.builder = JSDocInfo_Builder{props: props}
	props.Clear()
	if i := r.builder.build(); i != nil {
		t.Error("a new builder has something to build")
	}
	if i := r.builder.build_1(true); i.propertyKeysBitset != 0 {
		t.Error("a property of the comment before")
	}
}
