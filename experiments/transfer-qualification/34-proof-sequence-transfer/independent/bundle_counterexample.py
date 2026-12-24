"""Owned-file and SQLite example: locally positive facts do not form a verified pair.

No user data or game input. A neutral asset importer accepts either complete
bundle: matching intended asset identity AND release metadata for THAT bundle.
"""
import hashlib,json,sqlite3,tempfile
from pathlib import Path

TARGET=b"expected fixture object\n"
H=hashlib.sha256(TARGET).hexdigest()
SCENARIOS={
    # A and D positive separately; neither bundle meets both conditions.
    'cross_bundle':[(TARGET,2),(b'other',3)],
    'valid_ab':[(TARGET,3),(b'other',3)],
    'valid_cd':[(b'other',2),(TARGET,3)],
    'no_valid':[(b'other',2),(b'other',3)],
}

def observations(spec):
    return [v for payload,revision in spec for v in (hashlib.sha256(payload).hexdigest()==H,revision==3)]


def wrong(read):return (read[0] or read[2]) and (read[1] or read[3])


def right(read):return (read[0] and read[1]) or (read[2] and read[3])


def physical_file(root, spec):
    for i,(payload,revision) in enumerate(spec):
        p=root/str(i);p.mkdir(parents=True)
        (p/'asset.bin').write_bytes(payload)
        (p/'manifest.json').write_text(json.dumps({'generation':revision}))
    # Four cheap point observations; same roots must be bound to the checks.
    read=[]
    for i in range(len(spec)):
        p=root/str(i)
        read.extend([hashlib.sha256((p/'asset.bin').read_bytes()).hexdigest()==H,
                     json.loads((p/'manifest.json').read_text())['generation']==3])
    # Independent verifier reads complete physical bundle and checks conjunction.
    valid=[]
    for p in root.iterdir():
        asset=(p/'asset.bin').read_bytes()
        meta=json.loads((p/'manifest.json').read_text())
        if asset==TARGET and meta=={'generation':3}:valid.append(p.name)
    return {'points':read,'naive_cross_bundle':wrong(read),'bundle_bound':right(read),'verified_valid_bundles':sorted(valid)}


def physical_sql(path,spec):
    db=sqlite3.connect(path)
    db.executescript('CREATE TABLE assets(bundle INTEGER PRIMARY KEY,bytes BLOB);CREATE TABLE release(bundle INTEGER PRIMARY KEY,generation INTEGER);')
    db.executemany('INSERT INTO assets VALUES(?,?)',[(i,x[0]) for i,x in enumerate(spec)])
    db.executemany('INSERT INTO release VALUES(?,?)',[(i,x[1]) for i,x in enumerate(spec)])
    db.commit();db.close()
    r=sqlite3.connect(path.resolve().as_uri()+'?mode=ro',uri=True)
    try:
        read=[]
        for i in range(len(spec)):
            payload=r.execute('SELECT bytes FROM assets WHERE bundle=?',(i,)).fetchone()[0]
            revision=r.execute('SELECT generation FROM release WHERE bundle=?',(i,)).fetchone()[0]
            read.extend([hashlib.sha256(payload).hexdigest()==H,revision==3])
        # Fresh read-only independent relational witness: joins on bundle identity.
        valid=[str(row[0]) for row in r.execute('SELECT a.bundle FROM assets a JOIN release m ON a.bundle=m.bundle WHERE a.bytes=? AND m.generation=3 ORDER BY a.bundle',(TARGET,))]
        return {'points':read,'naive_cross_bundle':wrong(read),'bundle_bound':right(read),'verified_valid_bundles':valid}
    finally:r.close()


def revision_split(path):
    """Individually complete observations at two different owner revisions are not a pair."""
    db=sqlite3.connect(path)
    db.executescript('CREATE TABLE owner_rev(n INTEGER);INSERT INTO owner_rev VALUES(1);CREATE TABLE bundle(asset BLOB,manifest_gen INTEGER);')
    db.execute('INSERT INTO bundle VALUES(?,?)',(TARGET,2));db.commit();db.close()
    def read(bit):
        r=sqlite3.connect(path.resolve().as_uri()+'?mode=ro',uri=True)
        try:
            r.execute('BEGIN')
            n=r.execute('SELECT n FROM owner_rev').fetchone()[0]
            a,m=r.execute('SELECT asset,manifest_gen FROM bundle').fetchone()
            return {'snapshot':n,'observed':a==TARGET if bit=='asset' else m==3,'valid_pair':a==TARGET and m==3}
        finally:r.close()
    first=read('asset')
    db=sqlite3.connect(path)
    db.execute('BEGIN IMMEDIATE')
    db.execute('UPDATE owner_rev SET n=2');db.execute('UPDATE bundle SET asset=?,manifest_gen=3',(b'other',))
    db.commit();db.close()
    later=read('metadata')
    assert first['snapshot']!=later['snapshot'] and first['observed'] and later['observed']
    assert not first['valid_pair'] and not later['valid_pair']
    return {'first':first,'later':later,'must_refuse':True}


def run():
    report={}
    with tempfile.TemporaryDirectory(prefix='study34-bundles-') as td:
        root=Path(td)
        for name,spec in SCENARIOS.items():
            f=physical_file(root/name,spec);s=physical_sql(root/(name+'.db'),spec)
            assert f==s and f['points']==observations(spec)
            assert f['bundle_bound']==bool(f['verified_valid_bundles'])
            report[name]=f
        report['revision_switch']=revision_split(root/'revision.db')
    assert report['cross_bundle']['points']==[True,False,False,True]
    assert report['cross_bundle']['naive_cross_bundle'] and not report['cross_bundle']['bundle_bound']
    assert not report['cross_bundle']['verified_valid_bundles']
    return report


if __name__=='__main__':print(json.dumps(run(),sort_keys=True,indent=2))
