package closure

import "testing"

func TestJsDocLazyString(t *testing.T) {
	s := new_JsDocTokenStream_String(" foo.bar.<b> @param baz*/")
	for _, w := range []struct {
		k JsDocToken
		s string
	}{{JsDocToken_STRING, "foo.bar"}, {JsDocToken_LEFT_ANGLE, "foo.bar"}, {JsDocToken_STRING, "b"}, {JsDocToken_RIGHT_ANGLE, "b"}, {JsDocToken_ANNOTATION, "param"}, {JsDocToken_STRING, "baz"}, {JsDocToken_EOC, "baz"}} {
		if k := s.getJsDocToken(); k != w.k || s.getString() != w.s {
			t.Errorf("token %v %q, want %v %q", k, s.getString(), w.k, w.s)
		}
	}
}
