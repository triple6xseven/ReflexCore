"""Real local SQLite effects; fixed-schedule counterexample. No user DB or game."""
from contextlib import closing
import json, tempfile, sqlite3
from pathlib import Path

def run():
    out=[]; prefixes=[]
    with tempfile.TemporaryDirectory(prefix='progress-pair-') as td:
        for original_settles in (False,True):
            for retry in (False,True):
                for keyed in (False,True):
                    db=Path(td)/f'generated_{int(original_settles)}_{int(retry)}_{int(keyed)}.db'
                    with closing(sqlite3.connect(db)) as writer:
                        writer.execute('CREATE TABLE outbox(item TEXT NOT NULL'+(' UNIQUE' if keyed else '')+')');writer.commit()
                        with closing(sqlite3.connect(db.resolve().as_uri()+'?mode=ro',uri=True)) as reader:
                            def observe():return tuple(r[0] for r in reader.execute('SELECT item FROM outbox ORDER BY rowid'))
                            def deliver():
                                # Only this generated schema uses a stable, known operation key.
                                writer.execute(('INSERT OR IGNORE' if keyed else 'INSERT')+' INTO outbox VALUES (?)',('owned-event',));writer.commit()
                            prefix=[(seq,ms,observe()) for seq,ms in enumerate((0,200,400))]
                            prefixes.append(prefix)
                            if retry:deliver()
                            # Pending delivery/timeout is deliberately revealed AFTER the policy decision.
                            if original_settles:deliver()
                            actual=observe();out.append(dict(original_settles=original_settles,retry=retry,idempotent_key=keyed,
                                  rows=len(actual),goal_exactly_once=actual==('owned-event',)))
    assert all(p==prefixes[0] for p in prefixes) and all(s[2]==() for s in prefixes[0])
    unkeyed=[r for r in out if not r['idempotent_key']]
    assert all(r['rows']==int(r['retry'])+int(r['original_settles']) for r in unkeyed)
    assert all(r['goal_exactly_once']==(r['retry'] != r['original_settles']) for r in unkeyed)
    assert all(r['goal_exactly_once'] for r in out if r['retry'] and r['idempotent_key'])
    return out
if __name__=='__main__':print(json.dumps(run(),indent=2))
