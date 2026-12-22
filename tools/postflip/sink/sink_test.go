package main

import (
	"testing"

	"postflip/golden"
)

// Left as they are: UsedAfter, HasElse, CondSets (the condition assigns the argument), Reads (the
// constructor reads a package variable), Calls (an argument is a call).
func TestSink(t *testing.T) { golden.Run(t) }
