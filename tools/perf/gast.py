"""gast.py FLAGS ROUNDS label=bin ... : three stages per binary, alternating order; wall/cpu/rss per stage, output hash;
at the end the median, over the rounds, of the time of each binary divided by that of the last one."""
import gzip,sys,os,subprocess,time,hashlib,shutil,statistics as st
flags,rounds=sys.argv[1],int(sys.argv[2]); B=[a.split("=",1) for a in sys.argv[3:]]
only=os.environ.get("STAGES","CHECKS,OPTIMIZATIONS,FINALIZATIONS").split(",")
W=os.path.join(os.environ.get("PERF_WORK","."),"work"); R={}
def run(cmd,log):
    t=time.perf_counter(); p=subprocess.Popen(cmd,stdout=open(log,"w"),stderr=subprocess.STDOUT)
    _,s,u=os.wait4(p.pid,0)
    if s: print("FAILED",cmd[0],s,open(log).read()[-600:]); sys.exit(1)
    return time.perf_counter()-t,u.ru_utime+u.ru_stime,u.ru_maxrss/1024
for r in range(rounds):
    for l,b in (B if r%2==0 else B[::-1]):
        d=f"{W}/{l}"; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+"/chunks")
        base=[b,"--flagfile="+flags,"--num_parallel_threads=1"]; res=[]
        for s in only:
            c=base+["--segment_of_compilation_to_run="+s]
            if s=="CHECKS": c+=["--filename_to_save_to="+d+"/c.state"]
            if s=="OPTIMIZATIONS": c+=["--filename_to_restore_from="+d+"/c.state","--filename_to_save_to="+d+"/o.state"]
            if s=="FINALIZATIONS": c+=["--filename_to_restore_from="+d+"/o.state","--chunk_output_path_prefix="+d+"/chunks/"]
            res.append(run(c,d+"/"+s+".log"))
        h=hashlib.sha256()
        for f in ["c.state","o.state"]+sorted("chunks/"+x for x in os.listdir(d+"/chunks")):
            if os.path.exists(d+"/"+f): h.update(f.encode()); b=open(d+"/"+f,"rb").read(); h.update(gzip.decompress(b) if f.endswith(".state") else b)
        R.setdefault(l,[]).append(res)
        print(l,r," ".join(f"{s[:3]} w{a:.2f} c{c:.2f} {m:.0f}M" for s,(a,c,m) in zip(only,res)),f"| wall {sum(x[0] for x in res):.2f} cpu {sum(x[1] for x in res):.2f} out {h.hexdigest()[:12]}",flush=True)
        shutil.rmtree(d+"/chunks")
if rounds>1:
    for l,_ in B: print("median",l,"wall %.2f cpu %.2f"%tuple(st.median(sum(x[i] for x in res) for res in R[l]) for i in(0,1)))
    names=[s[:3] for s in only]+["all"]
    for l,_ in B[:-1]:
        q=lambda i:[(sum(x[0] for x in R[l][r]) if i==len(only) else R[l][r][i][0])/(sum(x[0] for x in R[B[-1][0]][r]) if i==len(only) else R[B[-1][0]][r][i][0]) for r in range(rounds)]
        print("wall",l,"/",B[-1][0]," ".join("%s %.2f"%(n,st.median(q(i))) for i,n in enumerate(names)),"| per round"," ".join("%.2f"%v for v in q(len(only))))
