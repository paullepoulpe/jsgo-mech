package main

import (
	"testing"

	"postflip/golden"
)

func TestSelfclass(t *testing.T) { golden.RunDir(t, "testdata", []string{"Base"}) }
