"""diff.py JAVA RUST: how many files and nodes agree, and the first difference of the first files that do not."""
import sys
def files(p):
    name, lines = None, []
    for l in open(p):
        if l.startswith("== "):
            if name: yield name, lines
            name, lines = l[3:-1], []
        else: lines.append(l)
    yield name, lines
same = nodes = 0; bad = []; kinds = {}
for (n, a), (m, b) in zip(files(sys.argv[1]), files(sys.argv[2]), strict=True):
    assert n == m; nodes += len(a)
    if a == b: same += 1; continue
    i = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
    bad.append((n, i, a[i:i+1], b[i:i+1]))
    if len(a) == len(b):
        for x, y in zip(a, b):
            if x != y: k = (x.split()[1], y.split()[1]); kinds.setdefault(k, [0, x, y])[0] += 1
print(f"{same} files the same, {len(bad)} not; {nodes} nodes")
for n, i, x, y in bad[:12]: print(n.split("/")[-1], "line", i, "\n  java", *x, "\n  rust", *y)
for k, (c, x, y) in sorted(kinds.items(), key=lambda k: -k[1][0])[:25]: print(c, *k, "|", x.strip()[:90], "|", y.strip()[:90])
sys.exit(bool(bad))
