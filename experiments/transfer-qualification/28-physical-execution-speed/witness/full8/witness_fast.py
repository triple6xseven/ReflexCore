"""One query only for the eight-record independent full snapshot.

Study ABI only. Two-point planning reads and all file reads use the original
checker intact. No adapter API, cross-phase cache, or connection reuse.
"""
import hashlib
from pathlib import Path
import sqlite3

REFERENCE_SHA = "8558e87ff4e9b944dd9b504b547d2a2392a493941b7cdcd6dd0882062506a6ef"
ALL_SQL = ("SELECT record_id,a.payload,b.payload FROM immutable_source a "
           "JOIN current_output b USING(record_id) WHERE record_id BETWEEN ? AND ?")

def bind(reference):
    if hashlib.sha256(Path(reference.__file__).read_bytes()).hexdigest()!=REFERENCE_SHA:
        raise ValueError("unqualified independent witness source")
    legacy=reference.pairs
    def pairs(root,engine,indices):
        # Use the narrow qualified fast path. Small reads (including planning
        # observations), unusual iterables, and all file reads are unchanged.
        if (engine!="sqlite" or type(indices) not in (list,tuple,range) or len(indices)!=8):
            return legacy(root,engine,indices)
        ids=tuple(indices)
        if any(type(i) is not int or not 0<=i<8 for i in ids) or len(set(ids))!=8:
            return legacy(root,engine,ids)
        connection=sqlite3.connect((root/"source.sqlite3").as_uri()+"?mode=ro",uri=True)
        try:
            connection.execute("BEGIN")
            # Scope exactly 0..7, not a table-wide read. Limit malformed join
            # rows and reject ambiguous/missing identity rather than fetchone.
            rows=connection.execute(ALL_SQL,(0,7)).fetchmany(9)
            if len(rows)!=8:
                raise ValueError("missing or invalid row")
            by_id={}
            for i,a,b in rows:
                if (type(i) is not int or i not in ids or i in by_id
                        or type(a) is not bytes or type(b) is not bytes
                        or len(a)!=64 or len(b)!=64):
                    raise ValueError("missing or invalid row")
                by_id[i]=(a,b)
            return [by_id[i] for i in ids]
        finally:
            connection.close()
    return pairs
