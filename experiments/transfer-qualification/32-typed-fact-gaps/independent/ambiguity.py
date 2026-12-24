"""Physical owned-file and SQLite counterexamples; no external data, side effects are fixture creation only."""
import hashlib
import json
import sqlite3
import tempfile
from pathlib import Path


PAYLOAD=b"candidate for local software QA\n"
SHA=hashlib.sha256(PAYLOAD).hexdigest()


def read_file(root, parts, mode):
    names=sorted(p for part in parts for p in (root/part).iterdir() if p.is_file())
    match=[str(p.relative_to(root)) for p in names if hashlib.sha256(p.read_bytes()).hexdigest()==SHA]
    identities={(p.stat().st_dev,p.stat().st_ino) for p in names if str(p.relative_to(root)) in match}
    return {'scoped_paths':sorted(parts),'matching_names':match,'physical_objects':len(identities),
            'counted_reads':len(names),'mode':mode}


def file_world(root, world):
    for p in ('known','other'):(root/p).mkdir(parents=True)
    (root/'known'/'decoy').write_bytes(b"other payload")
    if world not in ('absent','hidden_only'):
        (root/'known'/'candidate').write_bytes(PAYLOAD)
    if world in ('hidden_only','duplicate'):
        (root/'other'/'candidate_copy').write_bytes(PAYLOAD)
    if world=='hardlink_alias':
        (root/'other'/'alternate_name').hardlink_to(root/'known'/'candidate')
    visible=read_file(root,('known',),'fixture_prefix_only')
    complete=read_file(root,('known','other'),'fixture_closed_world')
    return {
        'world':world,'partial':visible,'full':complete,
        'globally_present':bool(complete['matching_names']),
        'exactly_one_path':len(complete['matching_names'])==1,
        'exactly_one_object':complete['physical_objects']==1,
    }


def sql_world(path, world):
    db=sqlite3.connect(path)
    try:
        db.execute('CREATE TABLE catalog(scope TEXT, alias TEXT, payload BLOB, UNIQUE(scope, alias))')
        db.execute('INSERT INTO catalog VALUES(?,?,?)',('known','decoy',b'other payload'))
        if world not in ('absent','hidden_only'):
            db.execute('INSERT INTO catalog VALUES(?,?,?)',('known','candidate',PAYLOAD))
        if world in ('hidden_only','duplicate'):
            db.execute('INSERT INTO catalog VALUES(?,?,?)',('other','candidate',PAYLOAD))
        db.commit()
    finally:db.close()
    # Read-only independent connection. Key uniqueness is scoped to (scope,alias),
    # NOT alias or payload across both scopes.
    db=sqlite3.connect(path.resolve().as_uri()+'?mode=ro',uri=True)
    try:
        def query(scope):
            sql='SELECT scope,alias,payload FROM catalog'
            params=()
            if scope is not None:sql+=' WHERE scope=?';params=(scope,)
            sql+=' ORDER BY scope,alias'
            rows=db.execute(sql,params).fetchall()
            return {'scoped_rows':len(rows),'matches':[[s,a] for s,a,p in rows if hashlib.sha256(p).hexdigest()==SHA]}
        partial=query('known');full=query(None)
        index_columns=[r[2] for r in db.execute('PRAGMA index_info(sqlite_autoindex_catalog_1)')]
        return {'world':world,'partial':partial,'full':full,'unique_index_columns':index_columns,
                'globally_present':bool(full['matches']),'unique_global_name_match':len(full['matches'])==1}
    finally:db.close()


def revision_witness(path):
    """Use a real SQLite reader between revisions to expose stale negative facts."""
    db=sqlite3.connect(path)
    db.executescript('CREATE TABLE rev(i INTEGER); INSERT INTO rev VALUES(3);CREATE TABLE catalog(k TEXT PRIMARY KEY);')
    db.commit(); db.close()
    def read():
        r=sqlite3.connect(path.resolve().as_uri()+'?mode=ro',uri=True)
        try:
            r.execute('BEGIN')
            return {'rev':r.execute('SELECT i FROM rev').fetchone()[0],
                    'present':bool(r.execute('SELECT 1 FROM catalog WHERE k=?',('candidate',)).fetchone())}
        finally:r.close()
    old=read()
    db=sqlite3.connect(path)
    db.execute('BEGIN IMMEDIATE')
    db.execute('UPDATE rev SET i=4')
    db.execute('INSERT INTO catalog VALUES(?)',('candidate',))
    db.commit(); db.close()
    new=read()
    return {'old_complete_negative':old,'new_complete_positive':new,
            'same_revision':old['rev']==new['rev'],'reuse_old_to_claim_absent_at_new_revision':False}


def measure():
    file=[];sql=[]
    with tempfile.TemporaryDirectory(prefix='voi32-skeptic-') as d:
        r=Path(d)
        for world in ('absent','hidden_only','unique','duplicate','hardlink_alias'):
            file.append(file_world(r/world,world))
        for world in ('absent','hidden_only','unique','duplicate'):
            sql.append(sql_world(r/(world+'.db'),world))
        revision=revision_witness(r/'revision.db')
    for rows in (file,sql):
        by={x['world']:x for x in rows}
        assert by['absent']['partial']==by['hidden_only']['partial']
        assert by['unique']['partial']==by['duplicate']['partial']
        assert by['absent']['globally_present']==False and by['hidden_only']['globally_present']==True
    by={x['world']:x for x in file}
    assert by['unique']['exactly_one_path']==True and by['duplicate']['exactly_one_path']==False
    assert by['unique']['partial']==by['hardlink_alias']['partial']
    assert by['hardlink_alias']['exactly_one_object']==True and by['hardlink_alias']['exactly_one_path']==False
    assert revision['old_complete_negative']=={'rev':3,'present':False}
    assert revision['new_complete_positive']=={'rev':4,'present':True}
    return {'file':file,'sql':sql,'sqlite_revision':revision}


if __name__=='__main__':print(json.dumps(measure(),sort_keys=True,indent=2))
