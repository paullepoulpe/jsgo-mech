package closure

import "testing"

func TestLineStarts(t *testing.T) {
	text := "ab\ncd\r\n\n\u2028x\ry\n"
	n := String_length(text)
	f := new_SourceFile_parser("f", text)
	scanner := new_LineNumberScanner(f)
	var want []SourcePosition_util
	for i := int32(0); i <= n; i++ {
		want = append(want, scanner.getSourcePosition(i))
	}
	if want[n].line_ != 6 || want[n].column_ != 0 {
		t.Errorf("the end is at %d:%d", want[n].line_, want[n].column_)
	}
	scanner.rewindTo(want[1])
	scanner.getSourcePosition(n)
	for i := range want {
		for j := range want { // j after i, so that every remembered line is tried
			if f.position_(want[i].offset) != want[i] || f.position_(want[j].offset) != want[j] {
				t.Fatalf("position %d or %d", i, j)
			}
		}
	}
	r := new_SourceRange(want[1], want[8])
	if r.start() != want[1] || r.end() != want[8] || r.startLine() != want[1].line_ ||
		r.startColumn() != want[1].column_ || r.endLine() != want[8].line_ {
		t.Error("a range does not give back its positions")
	}
}
