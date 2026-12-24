"""Recreate independent DB states; only import other agent's public fixture declaration/build step."""
import argparse,sys,importlib.util, tempfile, sqlite3, json, hashlib, collections
from pathlib import Path
sys.dont_write_bytecode=True


def load_module(p):
    spec=importlib.util.spec_from_file_location('public_fixture_only',p)
    m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m


def decide(path,q,fault):
    conn=sqlite3.connect(path.resolve().as_uri()+'?mode=ro',uri=True)
    conn.execute("PRAGMA query_only=ON")
    conn.execute("BEGIN")
    s,a,g=(q[x] for x in ('scope','alias','generation'));inventory=q['operation']=='inventory_count'
    counters={'full':dict(queries=1,rows=0,fact_queries=0,fact_rows=0), 'targeted':dict(queries=1,rows=0,fact_queries=0,fact_rows=0)}
    try:
        # Completely independent ordered enumeration (not predicate-filtered answer path).
        def lookup_meta(t,args):
            return [r for r in conn.execute('SELECT * FROM '+t) if r[0:len(args)]==args]
        def bump(qn,row=0,fact=False,mode=None):
            for k,c in counters.items():
                if mode is not None and k!=mode:continue
                c['queries']+=qn;c['rows']+=row
                if fact:c['fact_queries']+=qn;c['fact_rows']+=row
        met=lookup_meta('scope_meta',(s,))
        bump(0,len(met))
        un=lambda reason:{'state':'unknown','reason':reason}
        if len(met)!=1:return un('scope_unavailable'),counters
        _,epoch,complete,allowed=met[0]
        if allowed!=1:return un('unauthorized'),counters
        if epoch!=g:return un('stale_scope'),counters
        if complete!=1:
            if inventory:return un('incomplete_scope'),counters
            cov=lookup_meta('key_coverage',(s,a));bump(1,len(cov))
            if len(cov)!=1 or cov[0][2]!=g:return un('incomplete_scope'),counters
        if fault:
            # Show SQLite actually denies this read in a fresh read-only snapshot.
            conn.set_authorizer(lambda op,table,*_:sqlite3.SQLITE_DENY
                                if op==sqlite3.SQLITE_READ and table=='facts' else sqlite3.SQLITE_OK)
            bump(1,0,True)
            try:conn.execute('SELECT * FROM facts').fetchall()
            except sqlite3.DatabaseError:return un('read_denied'),counters
            raise AssertionError('Denied fixture actually readable')
        # Don't consult producer's filtered SQL results or declaration labels.
        allrows=[x for x in conn.execute('SELECT scope,alias,identity,generation,kind,value,typeof(value) FROM facts') if x[0]==s]
        wanted=allrows if inventory else [x for x in allrows if x[1].encode('utf-8')==a.encode('utf-8')]
        bump(1,len(allrows),True,'full');bump(1,len(wanted) if inventory else min(2,len(wanted)),True,'targeted')
        def valid(r):
            if r[3]!=g:return 'stale_row'
            if r[4]!='count':return 'wrong_type'
            if r[6]=='null':return 'null'
            if r[6]!='integer' or not 0<=r[5]<=1000000:return 'wrong_type'
        if inventory:
            if any(valid(x) for x in wanted):return un('incomplete_inventory'),counters
            if len(set(r[1] for r in wanted))!=len(wanted):return un('ambiguous_alias'),counters
            return {'state':'observed_inventory_count','count':len(wanted),'generation':g},counters
        if len(wanted)>1:return un('ambiguous_alias'),counters
        if not wanted:return {'state':'absent','generation':g},counters
        r=wanted[0];bad=valid(r)
        if bad:return un(bad),counters
        return {'state':'observed','identity':r[2],'generation':g,'value':r[5]},counters
    finally:conn.close()


def run(module,receipts):
    source=load_module(module)
    rows=[json.loads(line) for line in receipts.read_text().splitlines()]
    result={'cases':0,'facts':collections.Counter(),'route_count':collections.Counter(),'counts':{'full':collections.Counter(),'targeted':collections.Counter()}}
    ids=set()
    with tempfile.TemporaryDirectory(prefix='voi32-sql-check-') as td:
        for i,row in enumerate(rows):
            assert row['id'] not in ids; ids.add(row['id'])
            # Only fixture generator and DB initialization from other owner.
            f=source.fixture(i); p=Path(td)/f'{i}.db';source.initialize(p,f)
            old_sha=hashlib.sha256(p.read_bytes()).hexdigest()
            assert old_sha==row['initial_file_sha256'] and p.stat().st_size==row['bytes']
            assert f[2]==row['query'] and f[1]==row['scenario']
            expected,counters=decide(p,row['query'],f[-1])
            assert expected==row['expected'],(i,expected,row['expected'])
            for arm,c in counters.items():
                observed=row[arm]
                assert observed['answer']==expected and all(observed[k]==v for k,v in c.items()),(i,arm,c,observed)
                result['counts'][arm].update(c)
            assert hashlib.sha256(p.read_bytes()).hexdigest()==old_sha
            result['facts'][expected.get('reason',expected['state'])]+=1
            result['route_count'][row['targeted']['route']]+=1
            result['cases']+=1
            p.unlink()
    return result


if __name__=='__main__':
    a=argparse.ArgumentParser(description=__doc__);a.add_argument('fixture',type=Path);a.add_argument('receipts',type=Path)
    p=a.parse_args();print(json.dumps(run(p.fixture,p.receipts),indent=2,sort_keys=True))
