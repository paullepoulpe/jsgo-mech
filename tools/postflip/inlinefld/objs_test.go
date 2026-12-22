package main

import (
	"testing"

	"postflip/golden"
)

// With -objs. Kept by value: Keeps.part. Refused: Twice (assigned again), Self (would hold
// itself by value), Compared (with another object), OtherShape (the constructor's shape).
func TestObjs(t *testing.T) { golden.RunDir(t, "testdata/objs", []string{"-v", "-objs"}) }

// With -slices. Kept by value: Stack.items (its class is made in blocks). Refused: Lazy (tested
// for nil), Given (assigned outside finit_).
func TestSlices(t *testing.T) { golden.RunDir(t, "testdata/slices", []string{"-v", "-slices"}) }
