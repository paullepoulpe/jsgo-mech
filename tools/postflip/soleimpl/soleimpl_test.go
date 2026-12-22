package main

import (
	"os"
	"os/exec"
	"strings"
	"testing"

	"postflip/golden"
)

func TestSoleimpl(t *testing.T) { golden.Run(t, "SOLEIMPL_CLASSES=testdata/classes.txt") }

// An interface that a second class implements, and a use of a value that the tool does not know,
// stop it.
func TestSoleimplRefuses(t *testing.T) {
	for want, src := range map[string]string{
		"implements I too": `type E struct{ C2 }
type C2 struct{}
func (*C2) value() int { return 0 }
func (*C2) nexts() []any { return nil }
func (*C2) next() I[string] { return nil }`,
		"a comparison with something else": `func cmp(x I[string], y any) bool { return x == y }`,
		"C has equals":                     `func (this *C[A]) equals(o any) bool { return false }`,
		"a use that is not known":          `func lit(x I[string]) []any { return []any{x} }`,
	} {
		dir := t.TempDir()
		for _, f := range []string{"g_0casts.go", "g_cases.go", "rt_stub.go"} {
			b, err := os.ReadFile("testdata/in/" + f)
			if err != nil {
				t.Fatal(err)
			}
			os.WriteFile(dir+"/"+f, b, 0o644)
		}
		os.WriteFile(dir+"/g_more.go", []byte("package closure\n\n"+src+"\n"), 0o644)
		cmd := exec.Command("go", "run", ".", "-n", dir)
		cmd.Env = append(os.Environ(), "SOLEIMPL_CLASSES=testdata/classes.txt")
		out, err := cmd.CombinedOutput()
		if err == nil || !strings.Contains(string(out), want) {
			t.Errorf("%s: not refused:\n%s", want, out)
		}
	}
}
