package main

import (
	"testing"

	"postflip/golden"
)

func TestFieldext(t *testing.T) {
	golden.RunDir(t, "testdata", []string{"C:rare,n,name=nullstr_", "E:list=emptyList_(),id"})
}
