package closure

type C struct{ stack []string }

func (this *C) Pop() string {
	if SequencedCollection_getLastT_[string](slicePtrViewT_(nil, &this.stack)) == "" {
		return ""
	}
	return SequencedCollection_removeLastT_[string](slicePtrViewT_(nil, &this.stack))
}

func Last(l list_[string]) string { return SequencedCollection_getLastT_[string](l) }
