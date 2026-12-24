"""One query per independent read snapshot, only for the eight-record study ABI.

No adapter implementation is imported. Source and output are fetched from the
actual read-only database independently of planning and execution. Every call
opens and closes its own connection; never reuse an observation across phases.
"""
import hashlib
from pathlib import Path
import sqlite3

REFERENCE_SHA = "8558e87ff4e9b944dd9b504b547d2a2392a493941b7cdcd6dd0882062506a6ef"
BATCH_SQL = tuple(None if n==0 else
    "SELECT record_id,a.payload,b.payload FROM immutable_source a "
    "JOIN current_output b USING(record_id) WHERE record_id IN (" +
    ",".join("?" for _ in range(n)) + ")" for n in range(9))
ALL_SQL = ("SELECT record_id,a.payload,b.payload FROM immutable_source a "
           "JOIN current_output b USING(record_id) WHERE record_id BETWEEN ? AND ?")


def bind(reference):
    """Fail closed on an unqualified reference source. Return the read function."""
    if hashlib.sha256(Path(reference.__file__).read_bytes()).hexdigest()!=REFERENCE_SHA:
        raise ValueError("unqualified independent witness source")

    def pairs(root, engine, indices):
        # The study uses only bounded, unique, explicitly selected integers.
        # Keep the original API for all other requests, including duplicate
        # indices, lazy iterators and empty requests. File reads are unchanged.
        if (engine!="sqlite" or type(indices) not in (list, tuple, range)
                or not 1<=len(indices)<=8):
            return reference.pairs(root,engine,indices)
        ids=tuple(indices)
        if any(type(i) is not int or not 0<=i<8 for i in ids) or len(set(ids))!=len(ids):
            return reference.pairs(root,engine,ids)
        connection=sqlite3.connect((root/"source.sqlite3").as_uri()+"?mode=ro",uri=True)
        try:
            connection.execute("BEGIN")
            # At most n+1 rows of an ill-formed join are materialized. Reject a
            # missing/ambiguous record rather than accidentally choosing a row.
            query,args=(ALL_SQL,(0,7)) if len(ids)==8 else (BATCH_SQL[len(ids)],ids)
            rows=connection.execute(query,args).fetchmany(len(ids)+1)
            if len(rows)!=len(ids):
                raise ValueError("missing or invalid row")
            by_id={}
            for i,a,b in rows:
                if (type(i) is not int or i not in ids or i in by_id
                        or type(a) is not bytes or type(b) is not bytes
                        or len(a)!=64 or len(b)!=64):
                    raise ValueError("missing or invalid row")
                by_id[i]=(a,b)
            # IN result ordering is not a contract. Preserve caller order.
            return [by_id[i] for i in ids]
        finally:
            connection.close()
    return pairs
