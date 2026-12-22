package closure

import "testing"

func TestLineStarts(t *testing.T) {
	text := "ab\ncd\r\n\n\u2028x\ry\n"
	lines := [...]int32{0, 0, 0, 1, 1, 1, 1, 2, 3, 4, 4, 5, 5, 6}
	columns := [...]int32{0, 1, 2, 0, 1, 2, 3, 0, 0, 0, 1, 0, 1, 0}
	if String_length(text)+1 != int32(len(lines)) {
		t.Fatal("the test is wrong")
	}
	f := new_SourceFile_parser("f", text)
	scanner := new_LineNumberScanner(f)
	check := func(i int) {
		t.Helper()
		if p := (SourcePosition_util{source: f, offset: int32(i)}); p.line() != lines[i] || p.column() != columns[i] {
			t.Errorf("offset %d is at %d:%d, want %d:%d", i, p.line(), p.column(), lines[i], columns[i])
		}
	}
	for i := range lines {
		scanner.getSourcePosition(int32(i))
		check(i)
	}
	scanner.rewindTo(SourcePosition_util{source: f, offset: 4})
	if scanner.lastLine != 1 || scanner.lastLineStart != 3 || scanner.nextLineStart != 7 {
		t.Errorf("rewound to line %d, %d to %d", scanner.lastLine, scanner.lastLineStart, scanner.nextLineStart)
	}
	scanner.getSourcePosition(int32(len(lines) - 1))
	for i := range lines {
		for j := range lines { // j after i, so that every remembered line is tried
			check(i)
			check(j)
		}
	}
	r := scannerRange_(f, 1, 8)
	if r.startLine() != 0 || r.startColumn() != 1 || r.endLine() != 3 {
		t.Error("a range does not know its lines")
	}
	for _, column := range [...]int32{0, 2147483647} {
		for _, line := range [...]int32{0, 7} {
			if p := new_SourcePosition_util(nil, 5, line, column); p.line() != line || p.column() != column || p.offset != 5 {
				t.Errorf("a made-up position is at %d:%d, want %d:%d", p.line(), p.column(), line, column)
			}
		}
	}
}

func scannerRange_(f *SourceFile_parser, start, end int32) SourceRange {
	return new_SourceRange(SourcePosition_util{source: f, offset: start}, SourcePosition_util{source: f, offset: end})
}
