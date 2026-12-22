package main

import (
	"testing"

	"postflip/golden"
)

// Left as they are: Early (a return that is not last), Defers, Captured (a later literal holds the
// variable), Shadow (the literal names a variable like the declared one), Args (a parameter) and
// Wider (the function returns another type).
func TestIife(t *testing.T) { golden.Run(t) }
