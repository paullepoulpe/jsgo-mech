// Package golden runs a post-flip tool on a copy of its testdata/in (a small package closure:
// g_cases.go holds the cases, rt_stub.go what they need of the runtime) and compares what it
// prints with testdata/want.txt and what it writes with testdata/want/<file>.txt. The output has
// to compile, and a second run has to change nothing. UPDATE=1 rewrites the expectations.
package golden

import (
	"bytes"
	"os"
	"os/exec"
	"path/filepath"
	"testing"
)

func Run(t *testing.T, env ...string) { RunDir(t, "testdata", nil, env...) }

// RunDir is Run with another directory than testdata and arguments for the tool.
func RunDir(t *testing.T, data string, args []string, env ...string) {
	tmp := t.TempDir()
	bin, dir := filepath.Join(tmp, "tool"), filepath.Join(tmp, "closure")
	if out, err := exec.Command("go", "build", "-o", bin, ".").CombinedOutput(); err != nil {
		t.Fatalf("build: %v\n%s", err, out)
	}
	ins, _ := filepath.Glob(data + "/in/*.go")
	if len(ins) == 0 {
		t.Fatal("no " + data + "/in")
	}
	put := func(name string, b []byte) {
		os.MkdirAll(filepath.Dir(name), 0o755)
		if err := os.WriteFile(name, b, 0o644); err != nil {
			t.Fatal(err)
		}
	}
	get := func(name string) []byte {
		b, err := os.ReadFile(name)
		if err != nil {
			t.Fatal(err)
		}
		return b
	}
	for _, in := range ins {
		put(filepath.Join(dir, filepath.Base(in)), get(in))
	}
	run := func() []byte {
		cmd := exec.Command(bin, append(args[:len(args):len(args)], dir)...)
		cmd.Env = append(os.Environ(), env...)
		var stderr bytes.Buffer
		cmd.Stderr = &stderr
		if err := cmd.Run(); err != nil {
			t.Fatalf("%v\n%s", err, stderr.String())
		}
		if out, err := exec.Command("gofmt", "-w", dir).CombinedOutput(); err != nil {
			t.Fatalf("gofmt of the output: %v\n%s", err, out)
		}
		return bytes.ReplaceAll(stderr.Bytes(), []byte(dir+string(filepath.Separator)), nil)
	}
	check := func(want string, got []byte) {
		if os.Getenv("UPDATE") != "" {
			put(want, got)
		} else if !bytes.Equal(get(want), got) {
			t.Errorf("%s differs; got:\n%s", want, got)
		}
	}
	check(data+"/want.txt", run())
	first := map[string][]byte{}
	for _, in := range ins {
		n := filepath.Base(in)
		first[n] = get(filepath.Join(dir, n))
		check(filepath.Join(data, "want", n+".txt"), first[n])
	}
	put(filepath.Join(dir, "go.mod"), []byte("module closure\n\ngo 1.24\n"))
	vet := exec.Command("go", "vet", ".")
	vet.Dir = dir
	if out, err := vet.CombinedOutput(); err != nil {
		t.Errorf("go vet of the output: %v\n%s", err, out)
	}
	os.Remove(filepath.Join(dir, "go.mod"))
	run()
	for n, b := range first {
		if !bytes.Equal(get(filepath.Join(dir, n)), b) {
			t.Errorf("the second run changed %s", n)
		}
	}
}
