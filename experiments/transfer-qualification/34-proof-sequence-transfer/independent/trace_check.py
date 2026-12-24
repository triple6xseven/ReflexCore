"""Independent Study34 schema and physical-cost invariants (no policy source imported)."""
import argparse,json,math,collections
from pathlib import Path

PLANS=('abcd','abdc','bacd','badc','cdab','cdba','dcab','dcba','none')
BUDGETS=(4,7)
SPLITS=dict(train=80,calibration=40,eval=80)


def check(test,msg):
    if not test:raise AssertionError(msg)


def questions(seq):return [str(x).lower() for x in seq]


def verify_trace(plan,record,costs,eligible,budget,settled):
    trace=questions(record['trace'])
    check(all(q in 'abcd' and len(q)==1 for q in trace),('question IDs',trace))
    check(len(set(trace))==len(trace),('duplicate question',trace))
    charge=sum(costs['abcd'.index(q)] for q in trace)
    check(charge==record['cost']<=budget,('cost',trace,charge,record['cost'],budget))
    check(record['completed'] is None or type(record['completed']) is bool,('completed',record))
    check(type(record['verified']) is bool,('verified',record))
    # Preserve missing verification; null is not a failure label.
    check(record['verified']==(record['completed'] is not None),('verification mismatch',record))
    if plan=='none':
        check(not trace and charge==0,('none',record))
        return
    check(plan in PLANS,plan)
    if settled:
        check(not trace and charge==0,('already settled',record))
    i=0;j=0
    rem=budget
    pair_complete=False
    for start in range(0,4,2):
        pair=plan[start:start+2]
        pair_id=0 if pair[0] in 'ab' else 1
        executed=[q for q in trace if q in pair]
        check(executed==list(pair[:len(executed)]),(plan,trace,'non-prefix pair'))
        if executed:
            check(trace[i:i+len(executed)]==executed,('interleaving',plan,trace))
            i+=len(executed)
            check(eligible[pair_id],('unauthorized pair',plan,trace))
            full_cost=sum(costs['abcd'.index(q)] for q in pair)
            check(full_cost<=rem,('unaffordable entire pair',plan,trace,rem,full_cost))
            rem-=sum(costs['abcd'.index(q)] for q in executed)
            pair_complete|=len(executed)==2
            j+=1
    check(i==len(trace),('extra read',plan,trace))
    check(not record['completed'] or settled or pair_complete,('terminal completion without complete pair',plan,trace))
    return {'paired_attempts':j,'fallback_attempt':j>1,'pair_completed':pair_complete}


def paired_bounds(rows,choices1,choices0,scale):
    """One unit benefit, charges scale*cost; same physical action's unknown cancels."""
    l=u=0.;unresolved=changed=0
    check(math.isfinite(scale) and scale>=0,'invalid multiplier')
    check(len(rows)==len(choices1)==len(choices0)>0,'unaligned rows')
    for row,p,q in zip(rows,choices1,choices0):
        if p==q:continue
        changed+=1
        a,b=(row['results'][i] for i in (p,q))
        ca,cb=(a['completed'],b['completed'])
        cost=(a['cost']-b['cost'])*scale
        l+=(0 if ca is None else int(ca))-(1 if cb is None else int(cb))-cost
        u+=(1 if ca is None else int(ca))-(0 if cb is None else int(cb))-cost
        unresolved+=ca is None or cb is None
    return {'n':len(rows),'changed':changed,'unknown_disagreements':unresolved,'interval':[l/len(rows),u/len(rows)]}


def inspect(rows):
    by=collections.defaultdict(list);counts=collections.Counter();costsum=collections.Counter()
    for r in rows:
        by[r['id']].append(r)
        check(r['budget'] in BUDGETS,('budget',r['budget']))
        check(len(r['features'])==8 and all(math.isfinite(x) and 0<=x<=1 for x in r['features']),('features',r['features']))
        check(len(r['costs'])==4 and all(type(x)==int and 1<=x<=3 for x in r['costs']),('costs',r['costs']))
        check(len(r['eligible'])==2 and all(type(x)==bool for x in r['eligible']),('eligible',r['eligible']))
        check(set(r['results'])==set(PLANS),('plans',r['results'].keys()))
        counts[r['split'],r['budget']]+=1
        for p,a in r['results'].items():
            verify_trace(p,a,r['costs'],r['eligible'],r['budget'],r['settled'])
            costsum[r['budget'],p]+=a['cost']
    check(len(by)==200 and len(rows)==400,('number',len(rows),len(by)))
    for ident,r in by.items():
        check(sorted(x['budget'] for x in r)==list(BUDGETS),('duplicated/missing budgets',ident))
        for field in ('features','costs','eligible','settled','split'):
            check(r[0][field]==r[1][field],('episode metadata differs across budget',ident,field))
    for (s,b),count in counts.items():check(SPLITS[s]==count,('split allocation',s,b,count))
    return {'episodes':len(by),'budget_rows':len(rows),'plan_records':len(rows)*len(PLANS),
            'split_counts':{f'{s}/{b}':v for (s,b),v in counts.items()},
            'charges':{f'{b}/{p}':v for (b,p),v in costsum.items()}}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('rows',type=Path);a=p.parse_args()
    print(json.dumps(inspect([json.loads(l) for l in a.rows.read_text().splitlines()]),indent=2,sort_keys=True))
