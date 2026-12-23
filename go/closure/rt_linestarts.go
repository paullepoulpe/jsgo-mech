package closure

import "sort"

// lineStarts_ is the offset at which each line of a file starts, for the lines that a LineNumberScanner
// went over (post-flip). A file is parsed by one thread and read by one thread afterwards.
type lineStarts_ struct {
	at   []int32
	last int32 // the line found last: the next question is mostly about it or the one after
}

func (l *lineStarts_) add(line, start int32) {
	if l.at == nil {
		l.at = make([]int32, 0, 256)
	}
	if int(line) == len(l.at) { // else the scanner was rewound
		l.at = append(l.at, start)
	}
}

func (l *lineStarts_) has(line int, offset int32) bool {
	return line < len(l.at) && l.at[line] <= offset && (line+1 == len(l.at) || offset < l.at[line+1])
}

func (l *lineStarts_) lineOf(offset int32) int32 {
	i := int(l.last)
	if l.has(i, offset) {
		return int32(i)
	}
	if i++; !l.has(i, offset) {
		i = sort.Search(len(l.at), func(i int) bool { return l.at[i] > offset }) - 1
	}
	l.last = int32(i)
	return int32(i)
}
