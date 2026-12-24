"""Same persistent protocol using qualified exact Python comparator as control."""
import sys
import marginal_fast
from protocol import *
def process(frame):
    id=REQUEST.unpack(frame)[1]
    try:
        id,parents,weights,cap,prior,mask,values,impute=decode(frame)
        graph=[tuple(j for j in range(8) if p&(1<<j)) for p in parents]
        before=[bool(prior&(1<<i)) for i in range(8)]
        obs=[(i,bool(values&(1<<i))) for i in range(8) if mask&(1<<i)]
        rows=marginal_fast.scores(graph,weights,cap,before,obs,impute_only=impute)
        nums=[rows[o][0] for o in marginal_fast.ORDERS];den=rows[marginal_fast.ORDERS[0]][1]
        assert all(v[1]==den for v in rows.values())
        return RESPONSE.pack(OK,id,0,max(range(6),key=lambda i:nums[i]),b'\0\0',den,*nums)
    except (ValueError,OverflowError,struct.error):return error(id)
def main():
    source=sys.stdin.buffer;dest=sys.stdout.buffer
    while True:
        b=source.read(REQUEST.size)
        if not b:return
        if len(b)!=REQUEST.size:raise SystemExit(2)
        dest.write(process(b));dest.flush()
if __name__=='__main__':main()
