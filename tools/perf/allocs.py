"""allocs.py BIN STAGE N [bytes [FRAME]]: who allocates in stage c or o: the first program method above the
runtime's collections and helpers, with the two most frequent ways from it to the allocation. BIN was counted with
PROF=1 count.sh BIN. With "bytes" by size instead of number; FRAME (a regular expression) keeps only
the allocations made at a function that matches it."""
import collections,os,re,subprocess,sys
W=os.environ.get("PERF_WORK","."); b,st,n=sys.argv[1:4]; size=sys.argv[4:5]==["bytes"]; frame=sys.argv[5] if len(sys.argv)>5 else ""
rt=re.compile(r'^(\(\*?(T(List|Map|Set|Deque|PQueue)\b|T(List|Map|Set|Deque|PQueue)\[|t[a-z]|iter|str|slab|gslab|rslab|htab|edgeList|i32|pb|jeach|foreach|troom|line|mapI|filterI|jsdocRoom|Immutable|Erased|Simple|bufferH|Hamt|LinkedId|Matcher|Pattern|Splitter|refs_|each|text)|new[TA-Z_]|[a-z]|runtime|strings|Simple|Immutable|Iterables|Collections|List_|Map_|Set_|Object_|String_|Function|JString|SequencedC|Collection)')
p=subprocess.run(["go","tool","pprof","-sample_index="+("alloc_space" if size else "alloc_objects"),*(["-unit=kb"] if size else []),"-traces",f"{W}/bin/{b}",f"{W}/al/{b}.{st}.mem"],capture_output=True,text=True)
if p.returncode: sys.exit(p.stderr)
A=collections.Counter(); ways=collections.defaultdict(collections.Counter)
for x in re.split(r"^-+\+-+\n",p.stdout,flags=re.M)[1:]:
    L=[re.sub(r"jsgomech/closure\.|\(inline\)|go\.shape\.","",l.strip()) for l in x.split("\n") if l.strip() and "bytes:" not in l]
    m=re.match(r"([\d.]+)(?:kB)?\s+(.*)",L[0]) if L else None
    if not m or not re.search(frame,m[2]): continue
    F=[m[2]]+L[1:]
    for i,y in enumerate(F):
        if not rt.match(y):
            k=re.sub(r"-range\d+|\.func[\d.]*","",y)[:90].strip(); v=float(m[1]); A[k]+=v; ways[k][" < ".join(z[:44] for z in F[:i])[:120]]+=v; break
show=(lambda v:"%8.1f MB"%(v/1e3)) if size else (lambda v:"%9d"%v)
print(b,st,show(sum(A.values())))
for k,v in A.most_common(int(n)): print(show(v),k,"  |","; ".join("%s %s"%(show(c).strip(),w) for w,c in ways[k].most_common(2)))
