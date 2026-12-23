"""flags.py FLAGS N OUT: the first N chunks of the flag file of googleapis-bench (tools/bench of the jsgo
repository makes it: .cache/bench-inputs/googleapis-bench/flags.txt). The figures of PLAN-2X.md are for N = 1800."""
import sys
src,n,out=sys.argv[1],int(sys.argv[2]),sys.argv[3]
L=open(src).read().split("\n")
js=[l for l in L if l.startswith("--js=")]; ch=[l for l in L if l.startswith("--chunk=")]
other=[l for l in L if not l.startswith(("--js=","--chunk="))]
ch=ch[:n]; k=sum(int(c.split("=",1)[1].split(":")[1]) for c in ch)
open(out,"w").write("\n".join(other[:next((i for i,l in enumerate(other) if l==""),len(other))]+js[:k]+ch)+"\n")
print(n,"chunks",k,"files", "of", len(js))
