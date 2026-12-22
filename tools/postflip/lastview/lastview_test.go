package main

import (
	"testing"

	"postflip/golden"
)

// Left as it is: a list that is no view of a slice.
func TestLastview(t *testing.T) { golden.Run(t) }
