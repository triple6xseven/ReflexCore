"""Experimental owned fixture adapter, no product integration or persistent handles.

The baseline adapter's real write transactions and fresh read-only connections
remain in use. Schema is still validated *before* opening any record/stage
expression. In the same explicit read transaction, stage and requested rows
are read by one guarded statement with a mandatory independent status row.
No payload row is returned when stage is nonempty. No writes or reader
settings are changed. All table/statement text is closed, no user SQL.
"""
from contextlib import closing, contextmanager
from sqlite_adapter import SQLiteAdapter as BaselineAdapter

# Row shape: (kind, record_id_or_stage_flag, payload_a, payload_b).
# MATERIALIZED stage produces exactly one Boolean and is shared by both branches.
# The separate sentinel makes absence of record rows distinguishable from a
# retained stage. The conditional record branch preserves the requested domain.
_HEADER = """
WITH stage(dirty) AS MATERIALIZED (SELECT EXISTS(SELECT 1 FROM staged_repair))
SELECT 0 AS kind, dirty AS id, NULL AS a, NULL AS b FROM stage
UNION ALL
"""
_PROBE = _HEADER + """
SELECT 1, s.record_id, s.payload, o.payload FROM stage
JOIN immutable_source AS s ON NOT stage.dirty
JOIN current_output AS o ON o.record_id=s.record_id
WHERE s.record_id=?
ORDER BY kind,id
"""
_TABLE = {
 table: _HEADER+f"""
SELECT 1, r.record_id, r.payload, NULL FROM stage
JOIN {table} AS r ON NOT stage.dirty
ORDER BY kind,id
"""
 for table in ('immutable_source','current_output')
}


class SQLiteAdapter(BaselineAdapter):
    @contextmanager
    def _checked_schema(self):
        with closing(self._read_connection()) as reader:
            reader.execute("BEGIN")
            try:
                if self._schema_snapshot(reader) != self._schema:
                    raise RuntimeError("unexpected fixture schema")
                yield reader
                reader.execute("COMMIT")
            except BaseException:
                if reader.in_transaction:
                    reader.execute("ROLLBACK")
                raise

    def _guarded(self, statement, params=()):
        with self._checked_schema() as reader:
            rows=reader.execute(statement,params).fetchall()
            # This sentinel is computed from actual DB stage in the same snapshot.
            if not rows or rows[0] != (0,0,None,None):
                raise RuntimeError("unexpected retained stage; no repair attempted or committed")
            values=rows[1:]
        return values

    def _read_records(self, table):
        if table not in _TABLE:
            raise ValueError("unexpected record table")
        rows=self._guarded(_TABLE[table])
        if [row[1] for row in rows] != list(range(self._size)):
            raise RuntimeError("missing or foreign fixture records")
        return [self._payload(payload) for _,_,payload,_ in rows]

    def probe(self, i):
        self._active()
        self._index(i)
        rows=self._guarded(_PROBE,(i,))
        if len(rows)!=1 or rows[0][1]!=i:
            raise RuntimeError("missing fixture record during probe")
        return self._payload(rows[0][2])==self._payload(rows[0][3])
