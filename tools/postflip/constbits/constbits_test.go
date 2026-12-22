package main

import (
	"os"
	"os/exec"
	"strings"
	"testing"

	"postflip/golden"
)

func TestConstbits(t *testing.T) { golden.Run(t, "CONSTBITS_ROOTS=testdata/roots.txt") }

// An object whose self_ is set in another way stops the tool: it would have no constants.
func TestConstbitsRefuses(t *testing.T) {
	for want, src := range map[string]string{
		"self_ set to something else": "func other(a, b *Plain) { a.self_ = b }",
		"self_ set in a literal":      "func other(b *Plain) *Base { return &Base{self_: b} }",
	} {
		dir := t.TempDir()
		for _, f := range []string{"g_cases.go", "rt_stub.go"} {
			b, err := os.ReadFile("testdata/in/" + f)
			if err != nil {
				t.Fatal(err)
			}
			os.WriteFile(dir+"/"+f, b, 0o644)
		}
		os.WriteFile(dir+"/g_more.go", []byte("package closure\n\n"+src+"\n"), 0o644)
		cmd := exec.Command("go", "run", ".", "-n", dir)
		cmd.Env = append(os.Environ(), "CONSTBITS_ROOTS=testdata/roots.txt")
		out, err := cmd.CombinedOutput()
		if err == nil || !strings.Contains(string(out), want) {
			t.Errorf("%s: not refused:\n%s", want, out)
		}
	}
}
