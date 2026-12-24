"""Owned temp-only malformed fixture, freshness and identity negative controls."""
import argparse,hashlib,os,sqlite3,tempfile,sys
from pathlib import Path
import physical_audit as pa
def fixture():
    src=[hashlib.sha512(f'audit28-source:{i}'.encode()).digest() for i in range(8)]
    dst=[hashlib.sha512(f'audit28-dest:{i}'.encode()).digest() for i in range(8)]
    return src,dst
def rejected(fn):
    try:fn()
    except (OSError,ValueError,RuntimeError,sqlite3.Error):return
    raise AssertionError('unsafe operation admitted')
def runfile(cls,w):
    src,dst=fixture();checks=0
    def with_case(test):
        nonlocal checks
        with tempfile.TemporaryDirectory(prefix='audit28-file-') as d:
            parent=Path(d);root=parent/'parent'/'workspace';root.mkdir(parents=True)
            a=cls(root,src,dst)
            try:test(a,root,parent)
            finally:a.close()
        checks+=1
    def fresh(a,r,p):
        assert a.probe(0) is False
        (r/'output-00.bin').write_bytes(src[0]);assert a.probe(0) is True
        (r/'output-00.bin').write_bytes(dst[0]);assert a.probe(0) is False
        a.repair(0,False);a.repair(1,True)
        rows=w.pairs(r,'file',range(8));assert rows==[(b,b if i in (0,1) else dst[i]) for i,b in enumerate(src)]
    def leaf(a,r,p,kind):
        name=r/'output-00.bin';away=p/'foreign.bin';away.write_bytes(b'K'*64)
        if kind!='hardlink':name.rename(p/'old-leaf.bin')
        if kind=='symlink':name.symlink_to(away)
        elif kind=='hardlink':os.link(name,away.with_name('hardlink.bin'))
        elif kind=='fifo':os.mkfifo(name)
        elif kind=='replacement':name.write_bytes(dst[0])
        rejected(lambda:a.probe(0));rejected(lambda:a.repair(0,False));assert away.read_bytes()==b'K'*64
    def short(a,r,p):
        (r/'source-00.bin').write_bytes(b'short')
        (r/'output-00.bin').write_bytes(b'short')
        # Original direct probe measures equality, not length; independent
        # witness is essential for session admission of these malformed pairs.
        rejected(lambda:w.pairs(r,'file',[0]))
        rejected(lambda:a.repair(0,False))
    def large(a,r,p):
        (r/'output-00.bin').write_bytes(b'x'*65);rejected(lambda:a.probe(0))
        rejected(lambda:a.repair(0,False));rejected(lambda:w.pairs(r,'file',[0]))
        assert (r/'output-00.bin').stat().st_size==65
    def root_move(a,r,p):
        old=r.with_name('old');r.rename(old);r.mkdir();rejected(lambda:a.probe(0));rejected(lambda:a.repair(0,False))
        assert not list(r.iterdir()) and (old/'output-00.bin').read_bytes()==dst[0]
    def ancestor_link(a,r,p):
        old=(p/'parent').with_name('ancestor-old');(p/'parent').rename(old);(p/'parent').symlink_to(old,target_is_directory=True)
        rejected(lambda:a.probe(0));rejected(lambda:a.repair(0,False))
        assert (old/'workspace'/'output-00.bin').read_bytes()==dst[0]
    def extra(a,r,p):
        (r/'unexpected').write_bytes(b'X');rejected(lambda:a.probe(0));rejected(lambda:a.repair(0,False))
    for test in (fresh,short,large,root_move,ancestor_link,extra):with_case(test)
    for k in ('symlink','hardlink','fifo','replacement'):with_case(lambda a,r,p,k=k:leaf(a,r,p,k))
    return checks
def runsql(cls,w):
    src,dst=fixture();checks=0
    def with_case(test):
        nonlocal checks
        with tempfile.TemporaryDirectory(prefix='audit28-sql-') as d:
            root=Path(d);a=cls(root,src,dst)
            try:test(a,root)
            finally:a.close()
        checks+=1
    def change(root,sql,args=(),ignore=False):
        con=sqlite3.connect(root/'source.sqlite3')
        try:
            if ignore:con.execute('PRAGMA ignore_check_constraints=ON')
            con.execute(sql,args);con.commit()
        finally:con.close()
    def fresh(a,r):
        assert a.probe(0) is False
        change(r,'UPDATE current_output SET payload=? WHERE record_id=0',(src[0],));assert a.probe(0) is True
        change(r,'UPDATE current_output SET payload=? WHERE record_id=0',(dst[0],));assert a.probe(0) is False
        a.repair(0,False);a.repair(1,True)
        assert w.pairs(r,'sqlite',[1,0,1,7])==[(src[1],src[1]),(src[0],src[0]),(src[1],src[1]),(src[7],dst[7])]
        assert a.read_current()==[src[0],src[1],*dst[2:]]
        assert w.pairs(r,'sqlite',[7,6,5,4,3,2,1,0])==[(src[i],src[i] if i<2 else dst[i]) for i in range(7,-1,-1)]
    def stage(a,r):
        change(r,'INSERT INTO staged_repair VALUES(0,?)',(src[0],))
        rejected(lambda:a.probe(0));rejected(a.read_source);rejected(a.read_current);rejected(lambda:a.repair(0,False))
        assert w.pairs(r,'sqlite',[0])==[(src[0],dst[0])]
    def schema(a,r):
        change(r,'CREATE TABLE unexpected(p INTEGER)')
        rejected(lambda:a.probe(0));rejected(a.read_source);rejected(a.read_current)
    def malformed(a,r,kind):
        val=b'X'*65 if kind=='large' else (b'Y' if kind=='short' else 'Z'*64)
        change(r,'UPDATE current_output SET payload=? WHERE record_id=0',(val,),True)
        rejected(lambda:a.probe(0));rejected(a.read_current);rejected(lambda:a.repair(0,False));rejected(lambda:w.pairs(r,'sqlite',[0]));rejected(lambda:w.pairs(r,'sqlite',range(8)))
    def missing(a,r):
        change(r,'DELETE FROM current_output WHERE record_id=0')
        rejected(lambda:a.probe(0));rejected(a.read_current);rejected(lambda:a.repair(0,False));rejected(lambda:w.pairs(r,'sqlite',[0]));rejected(lambda:w.pairs(r,'sqlite',range(8)))
    for test in (fresh,stage,schema,missing):with_case(test)
    for k in ('large','short','text'):with_case(lambda a,r,k=k:malformed(a,r,k))
    return checks
def cached_reader_controls(cls):
    # Current candidate: idle RO connection only. A transaction/snapshot may
    # never span probes, failed readers must be retired; replaced path fails.
    import shutil
    src,dst=fixture()
    with tempfile.TemporaryDirectory(prefix='audit28-reader-') as d:
        parent=Path(d);root=parent/'root';root.mkdir();a=cls(root,src,dst)
        try:
            assert a.probe(0) is False and a._reader is not None and not a._reader.in_transaction
            with sqlite3.connect(root/'source.sqlite3') as w:w.execute('INSERT INTO staged_repair VALUES(0,?)',(src[0],))
            rejected(lambda:a.probe(0));assert a._reader is None
            with sqlite3.connect(root/'source.sqlite3') as w:w.execute('DELETE FROM staged_repair WHERE record_id=0');w.execute('UPDATE current_output SET payload=? WHERE record_id=0',(src[0],))
            assert a.probe(0) is True and not a._reader.in_transaction
            db=root/'source.sqlite3';old=parent/'original.sqlite3';db.rename(old);shutil.copyfile(old,db)
            before=db.read_bytes();before_old=old.read_bytes()
            rejected(lambda:a.probe(0));assert a._reader is None
            rejected(lambda:a.repair(1,False))
            assert db.read_bytes()==before and old.read_bytes()==before_old
        finally:a.close()
    with tempfile.TemporaryDirectory(prefix='audit28-reader-root-') as d:
        parent=Path(d);root=parent/'root';root.mkdir();a=cls(root,src,dst)
        try:
            assert a.probe(0) is False
            root.rename(parent/'old');root.mkdir();shutil.copyfile(parent/'old'/'source.sqlite3',root/'source.sqlite3')
            rejected(lambda:a.probe(0));rejected(lambda:a.repair(0,False))
        finally:a.close()
    return 3

def short_read_controls(cls):
    # Force actual short read chunks without supplying any cached/generated
    # bytes in place of OS records. Preserve the reference 65-byte cap.
    from unittest.mock import patch
    src,dst=fixture();checks=0
    for size in (0,1,7,63,64,65):
        for chunk in (1,7,64,65):
            with tempfile.TemporaryDirectory(prefix='audit28-partial-') as d:
                r=Path(d);adapter=cls(r,src,dst)
                try:
                    value=b'q'*size;(r/'output-00.bin').write_bytes(value)
                    orig=os.read
                    with patch.object(os,'read',lambda fd,n:orig(fd,min(n,chunk))):
                        if size==65:rejected(adapter.read_current)
                        else:assert adapter.read_current()==[value,*dst[1:]]
                finally:adapter.close()
                checks+=1
    return checks

if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--studies',type=Path,required=True)
    for n in ('file','sqlite','integrity'):p.add_argument('--'+n,type=Path,required=True)
    a=p.parse_args();e,_,_,w,_=pa.init(a.studies);ce=pa.candidate_exp(e,a.file,a.sqlite);wm=pa.load('witness_fast',a.integrity)
    import types
    cw=types.SimpleNamespace(pairs=wm.bind(w) if hasattr(wm,'bind') else wm.pairs)
    import json
    print(json.dumps({'file_before':runfile(e.FileAdapter,w),'file_after':runfile(ce.FileAdapter,cw),'sqlite_before':runsql(e.SQLiteAdapter,w),'sqlite_after':runsql(ce.SQLiteAdapter,cw),'candidate_cached_reader_controls':cached_reader_controls(ce.SQLiteAdapter),'partial_read_before':short_read_controls(e.FileAdapter),'partial_read_after':short_read_controls(ce.FileAdapter)}))
