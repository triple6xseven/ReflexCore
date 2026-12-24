"""Independent aggregation of frozen synthetic policy receipts, without regenerating or fitting."""
import argparse,collections,json
from pathlib import Path


def run(receipts,report):
    records=[json.loads(line) for line in receipts.read_text().splitlines()]
    result={}
    pairs=collections.Counter()
    distinct_ids=set()
    for rec in records:
        ident=rec['id']
        assert ident not in distinct_ids;distinct_ids.add(ident)
        for level,panel in rec['budgets'].items():
            for policy,r in panel.items():
                group=result.setdefault(level,{}).setdefault(policy,collections.Counter({k:0 for k in ('assigned','budget_refuse','certified','duplicate_records','no','queries','read_records','refuse','work','yes')}))
                assert r['answer'] in (rec['truth'],'budget_refuse')
                assert len(set(r['trace']))==r['queries']==len(r['trace'])
                assert r['work']<=rec['limits'][level]
                assert r['unique_records']+r['duplicate_records']==r['records']
                group['assigned']+=1;group['work']+=r['work'];group['queries']+=r['queries'];group['duplicate_records']+=r['duplicate_records'];group['read_records']+=r['records'];group[r['answer']]+=1;group['certified']+=r['answer']!='budget_refuse'
            a,b=(panel[k] for k in ('adaptive','fixed'))
            if level=='plan':
                assert a['answer']==b['answer']==rec['truth']
                assert a['work']<=b['work']
                pairs['strictly_cheaper']+=a['work']<b['work']
                pairs['ties']+=a['work']==b['work']
    assert distinct_ids==set(range(256,768))
    assert json.loads(report.read_text())==result
    return {'receipt_count':sum(x['assigned'] for v in result.values() for x in v.values()),'paired_plan':dict(pairs),'aggregate':result}

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('receipts',type=Path);p.add_argument('report',type=Path);a=p.parse_args();print(json.dumps(run(a.receipts,a.report),sort_keys=True,indent=2))
