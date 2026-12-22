package closure

type G[N any] struct {
	list  TList[N]
	field ListT[N]
	mixed ListT[string]
}

func (g *G[N]) edges() ListT[N] { return g.list.asListT() }

func (g *G[N]) uses(o any) ListT[N] {
	var e ListT[N] = g.edges()
	for x := range elemsT_(g.edges()) {
		e.add_t(x)
	}
	it := jeachOf_(e)
	for it.next() {
		g.take(e, e.get_t(0))
	}
	if e == nil || e.contains(o) {
		return nil
	}
	g.field = e
	return g.field
}

func (g *G[N]) take(l ListT[N], x N) int32 { return l.size() }

// Left: another value flows in, a parameter of a method that an interface has, a function used
// as a value, the result of a function literal.
func (g *G[N]) kept(l *TList[string]) ListT[string] {
	g.mixed = l.asListT()
	g.mixed = other_()
	return g.mixed
}

type Runner interface{ run(l ListT[string]) }

func (g *G[N]) run(l ListT[string]) {}

func asValue(l ListT[string]) ListT[string] { return l }

func calls(g *G[string], l *TList[string]) {
	g.run(l.asListT())
	f := asValue
	f(l.asListT())
	h := func() ListT[string] { return g.edges() }
	h()
}

func mapUse(m *TMap[string, int], k string, o any) int {
	var v MapT[string, int] = m.asMapT()
	return v.get_t(boxT_(k)) + v.get_t(o)
}
