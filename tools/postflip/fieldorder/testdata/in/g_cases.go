package closure

type Base struct {
	self_ any
	flag  bool
}

// kinds between references; the embedded class stays first
type Mixed struct {
	Base
	kind_ uint8 // its kind
	name  string
	done  bool
	// how many
	count int32
	next  *Mixed
	total int64
}

// nothing to gain
type Tight struct {
	name string
	done bool
}

// built by position: left
type Pair struct {
	a bool
	b *Pair
	c bool
}

func pair() Pair { return Pair{true, nil, false} }

// a loose comment: left
type Loose struct {
	a bool
	b *Pair
	c bool

	// nothing follows
}

// type parameters: left
type Gen[T any] struct {
	a bool
	b *T
	c bool
}

func use() (Mixed, Loose, Gen[int]) { return Mixed{kind_: 1, done: true}, Loose{}, Gen[int]{} }
