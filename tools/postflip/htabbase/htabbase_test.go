package main

import (
	"testing"

	"postflip/golden"
)

// Left as they are: Unguarded (no test of the flag before the read), Between (a statement between
// the test and the read) and OtherRecv (the test is of another object).
func TestHtabbase(t *testing.T) { golden.Run(t) }
