from __future__ import annotations
import dataclasses, hashlib, json, pathlib, random
import study

def diagnostic_cases():
    out=[]
    forbidden={c.id for c in study.cases()}
    for i in range(24):
        rng=random.Random(0xCE4E_2026_1224_7000+i);n=8+rng.randrange(6);age=rng.randrange(9)
        id=(0x90<<32)|i;assert id not in forbidden
        old=[rng.randrange(3)==0 for _ in range(n)];now=old.copy()
        for j in range(n):
            if rng.randrange(8)<min(age,3):now[j]=not now[j]
        if all(now):now[0]=False
        if age==0:old=now.copy()
        expected=tuple(study.payload(id,j,'expected') for j in range(n));initial=tuple(expected[j] if now[j] else study.payload(id,j,'wrong') for j in range(n))
        out.append(study.Case(99,'SourceTest',i,id,age,tuple(old),tuple(now),expected,initial))
    return out

def run():
    here=pathlib.Path(__file__).parent
    records=[]
    for c in diagnostic_cases():
        d=dataclasses.replace(c,panel='TargetTest')
        assert study.acquire_prior(c)['mask']==study.acquire_prior(d)['mask']==list(c.old)
        assert study.observe(c)['candidates']==study.observe(d)['candidates']
        for action in range(6):
            a=study.execute(c,study.observe(c),action);b=study.execute(d,study.observe(d),action)
            records.append({'id':c.id,'chosen_id':action,'sql':a['witness'],'file':b['witness'],'same':a['witness']==b['witness']})
    result={'scope':'separate actual storage engines, same logical work semantics; no fit or timing inference','cases':24,'pairs':len(records),'verified_pairs':sum(x['sql']['status']==x['file']['status']=='Verified' for x in records),'unavailable_pairs':sum(x['sql']['status']!='Verified' or x['file']['status']!='Verified' for x in records),'exact_witness_matches':sum(x['same'] for x in records),'mismatches':[x for x in records if not x['same']],'records':records}
    print(json.dumps(result,sort_keys=True,indent=2))
if __name__=='__main__':run()
