package main

import (
	"os"
	"os/exec"
	"strings"
	"testing"

	"postflip/golden"
)

// Not listed, so left: Other. An owner whose object is copied, and a constructor of another
// shape, stop the tool.
func TestSlabs(t *testing.T) { golden.Run(t, "SLABS_CLASSES=testdata/classes.txt") }

func TestSlabsRefuses(t *testing.T) {
	for _, l := range []string{"Box_Entry in Copied", "Lit", "Plain in Box", "Gone"} {
		f := t.TempDir() + "/classes.txt"
		if err := os.WriteFile(f, []byte(l+"\n"), 0o644); err != nil {
			t.Fatal(err)
		}
		cmd := exec.Command("go", "run", ".", "-n", "testdata/in")
		cmd.Env = append(os.Environ(), "SLABS_CLASSES="+f)
		out, err := cmd.CombinedOutput()
		if err == nil || !strings.Contains(string(out), "nothing written") {
			t.Errorf("%q is accepted:\n%s", l, out)
		}
		t.Logf("%q: %s", l, out)
	}
}
