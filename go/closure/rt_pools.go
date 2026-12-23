package closure

import "unsafe"

// Collections in blocks (post-flip): most lists, sets and maps of the compiler hold a few
// elements. Their headers and first arrays come from blocks that the converters of the element
// types keep, not from the heap one by one.

// tpools_ are the blocks for collections of one element type. A dead collection keeps what its
// elements reach while a neighbour in its block lives, so blocks are for elements that reach
// nothing (strings, numbers, handles) or nothing that dies before the stage does (types, colors)
// or before the parse of a file (trees) or the pass (its records) does; see init. The rest are objects of their own.
type tpools_[T any] struct {
	on     bool
	lists  slab_[TList[T]]
	deques slab_[TDeque[T]]
	arrays troom_[T]
	sets   any   // *slab_[tset4_[T]] (T has to be comparable for the type)
	maps   []any // *slab_[TMap[T, V]] of the value types met so far
}

// pools_ are those whose elements refer to other objects; dropSlabs_ lets go of their open blocks.
var pools_ = []interface{ drop_() }{
	&tc_p_JSType.pools, &tch_p_JSType.pools, &tc_p_ObjectType.pools, &tch_p_ObjectType.pools,
	&tc_p_TemplateType.pools, &tch_p_TemplateType.pools, &tc_p_FunctionType_Parameter.pools,
	&tc_p_Property.pools, &tc_p_Color.pools, &tch_p_Color.pools,
	&tc_p_ParseTree.pools, &tc_p_Comment.pools,
	// what a pass finds and keeps until its end
	&tc_p_GlobalNamespace_Ref.pools, &tc_p_GlobalNamespace_Name.pools, &tc_p_InlineFunctions_Reference.pools,
	&tc_p_InlineFunctions_FunctionState.pools, &tc_p_Reference.pools, &tc_p_Var.pools,
	&tc_p_ReferenceCollection.pools, &tc_p_RemoveUnusedCode_Removable.pools, &tc_p_PureFunctionIdentifier_AmbiguatedFunctionSummary.pools,
	&tc_p_ColorGraphNode.pools, &tc_p_PropertyClustering.pools, &tc_p_FunctionArgumentInjector_ParamArgPair.pools,
	&tc_p_CrossChunkCodeMotion_GlobalSymbol.pools, &tc_p_CrossChunkCodeMotion_DeclarationStatementGroup.pools, &tc_p_CrossChunkReferenceCollector_TopLevelStatement.pools,
	&tc_p_DeadPropertyAssignmentElimination_PropertyWrite.pools, &tc_p_DeadPropertyAssignmentElimination_Property.pools, &tc_p_JSChunk.pools,
	&tc_p_CompilerInput.pools, &tc_p_JSTypeReconserializer_SeenTypeRecord.pools, &tc_p_ColorId.pools,
	&tc_p_DependencyInfo_Require.pools, &tc_p_ModuleMetadataMap_ModuleMetadata.pools, &tch_p_Var.pools,
	&tch_p_ColorId.pools, &tch_p_DependencyInfo_Require.pools, &tch_p_ModuleMetadataMap_ModuleMetadata.pools,
}

func (p *tpools_[T]) drop_() { *p = tpools_[T]{on: true} }

func init() {
	tc_string.pools.on, tc_Node.pools.on, tc_strId.pools.on, tunit_.pools.on = true, true, true, true
	for _, p := range pools_ {
		p.drop_()
	}
}

type tset4_[K comparable] struct {
	TSet[K]
	k [4]K
}

// troom_ cuts short arrays from blocks of 64 elements (the first ones are smaller).
type troom_[T any] struct {
	block []T // what is left
	size  int
}

// of is an empty slice with capacity n, of memory that nothing has used.
func (p *tpools_[T]) of(n int) []T {
	r := &p.arrays
	if !p.on || n > 8 {
		return make([]T, 0, n)
	}
	if len(r.block) < n {
		r.size = min(max(2*r.size, 8), 64)
		r.block = make([]T, r.size)
	}
	a := r.block[:0:n]
	r.block = r.block[n:]
	return a
}

// trim is a without its unused capacity, which the next array gets when a was cut last.
func (p *tpools_[T]) trim(a []T) []T {
	r := &p.arrays
	n, c := len(a), cap(a)
	if free := c - n; free > 0 && c <= 8 && len(r.block) > 0 && r.size-len(r.block) >= c { // (else a is no part of the block, only beside it)
		var t T
		end := unsafe.Add(unsafe.Pointer(unsafe.SliceData(a)), uintptr(c)*unsafe.Sizeof(t))
		if end == unsafe.Pointer(&r.block[0]) && unsafe.Sizeof(t) != 0 {
			r.block = unsafe.Slice((*T)(unsafe.Add(end, -int(uintptr(free)*unsafe.Sizeof(t)))), len(r.block)+free)
		}
	}
	return a[:n:n]
}

// tsetRoom_ is an empty set with room for four elements.
func tsetRoom_[K comparable](kc *tconv_[K]) *TSet[K] {
	if !kc.pools.on {
		s := &tset4_[K]{}
		s.kc, s.vc, s.keys = kc, tunit_, s.k[:0]
		return &s.TSet
	}
	p, ok := kc.pools.sets.(*slab_[tset4_[K]])
	if !ok {
		p = &slab_[tset4_[K]]{}
		kc.pools.sets = p
	}
	s := p.next()
	s.kc, s.vc, s.keys = kc, tunit_, s.k[:0]
	return &s.TSet
}

// tmapNext_ is a zero map header.
func tmapNext_[K comparable, V any](kc *tconv_[K]) *TMap[K, V] {
	for i, x := range kc.pools.maps {
		if p, ok := x.(*slab_[TMap[K, V]]); ok {
			if i > 0 { // the types asked for most stay in front
				kc.pools.maps[i], kc.pools.maps[i-1] = kc.pools.maps[i-1], x
			}
			return p.next()
		}
	}
	p := &slab_[TMap[K, V]]{}
	kc.pools.maps = append(kc.pools.maps, p)
	return p.next()
}

// tlistConcat_ is the elements of a, then those of b, neither of which changes any more.
func tlistConcat_[T any](c *tconv_[T], a, b *TList[T]) *TList[T] {
	if len(a.items) == 0 {
		return b
	}
	if len(b.items) == 0 {
		return a
	}
	l := newTListN_(c, int32(len(a.items)+len(b.items)))
	l.items = append(append(l.items, a.items...), b.items...)
	return l
}

var strBoxes_ slab_[string]

var strProto_ any = ""

// strbox_ is any(s), its string header in a block.
func strbox_(s string) any {
	p := strBoxes_.next()
	*p = s
	v := strProto_
	(*eface_)(unsafe.Pointer(&v)).data = unsafe.Pointer(p)
	return v
}
