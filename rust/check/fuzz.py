"""fuzz.py FILES DIR N SEED: N copies of files of a list (one path a line) with damaged JSDoc comments, in
DIR, and the flag file DIR.txt for check.sh. The code around the comments stays valid."""
import random,re,sys,os
src,out,n,seed=sys.argv[1],sys.argv[2],int(sys.argv[3]),int(sys.argv[4]); random.seed(seed)
files=[l.strip() for l in open(src)]; os.makedirs(out,exist_ok=True)
tok=["{","}","<",">","(",")","[","]",",",":","|","=","!","?","*","...",".","@","\n * ","\n","\r\n"," ","@type ","@param ","@return ","@const ","@private ","@suppress {","@template T ","@template T := ","=:","@extends {","@implements {","@enum ","@typedef ","@fileoverview ","@license ","function(","new:","this:","void","typeof ","import","@this ","@define ","@throws ","@desc ","@lends ","@modifies {","@idGenerator {","\u00a0","é","null","Object<","@interface ","@constructor ","@record ","@final ","@abstract ","@override ","@nosideeffects ","@export ","@externs ","@mods {","@enhance ","@struct ","@dict ","\u2028"]
pool=[]; keep=[]
for f in files:
    t=open(f,encoding="utf8",newline="").read()
    if len(t)<60000 and t.count("/**")>5: keep.append((f,t))
def damage(m):
    c=m.group(0)
    if random.random()<.4: return c
    b=c[3:-2]
    for _ in range(random.choice([1,1,1,2,4])):
        i=random.randrange(len(b)+1); r=random.random()
        if r<.35: b=b[:i]+b[i+random.randint(1,3):]
        elif r<.8: b=b[:i]+random.choice(tok)+b[i:]
        else:
            j=random.randrange(len(b)+1); i,j=min(i,j),max(i,j); b=b[:j]+b[i:j][:60]+b[j:]
    b=b.replace("*/","* /")
    while b.endswith("*") and len(b)>1 or b[:1]=="/": b=b.rstrip("*") if b.endswith("*") else " "+b
    return "/**"+b+"*/"
fl=open(out+".txt","w")
for k in range(n):
    f,t=random.choice(keep)
    t=re.sub(r'/\*\*(?!/)[\s\S]*?\*/',damage,t); p=f"{out}/{k}.js"
    open(p,"w",encoding="utf8",newline="").write(t); fl.write(f"--js={p}\n")
