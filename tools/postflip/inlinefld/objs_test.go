package main

import (
	"testing"

	"postflip/golden"
)

// With -objs. Kept by value: Keeps.part. Refused: Twice (assigned again), Self (would hold
// itself by value), Compared (with another object), OtherShape (the constructor's shape).
func TestObjs(t *testing.T) { golden.RunDir(t, "testdata/objs", []string{"-v", "-objs"}) }
