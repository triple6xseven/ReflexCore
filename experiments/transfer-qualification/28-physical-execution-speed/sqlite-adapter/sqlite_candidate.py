"""Experimental single-owner SQLite reader reuse; not a generic filesystem API.

Only for the study's freshly materialized, exclusively owned fixture. Each
probe/read still uses a separate read-only SQLite connection from the writer,
a fresh transaction, the exact guarded schema/stage queries, and real requested
BLOBs. We reuse an idle connection within that fixture, never a transaction
or payload result. SQLite may reuse its normal page/statement cache.

Fail closed on observed database/root identity replacement or disappearance,
and retire the reader after any read failure. This does not claim safety
under hostile concurrent path swaps/ABA: use the baseline fresh-connection
adapter outside the explicitly owned, single-session fixture contract.
"""
from contextlib import contextmanager
import stat

from sqlite_adapter import SQLiteAdapter as BaselineAdapter


def _identity(path, expected_mode):
    st=path.lstat()
    if not expected_mode(st.st_mode) or st.st_ino<=0:
        raise RuntimeError("owned fixture path changed")
    return st.st_dev,st.st_ino


class SQLiteAdapter(BaselineAdapter):
    def __init__(self, root, expected, current):
        self._reader=None
        super().__init__(root,expected,current)
        try:
            self._root_identity = _identity(self.path.parent,stat.S_ISDIR)
            self._db_identity = _identity(self.path,stat.S_ISREG)
        except BaseException:
            super().close()
            raise

    def _check_identity(self):
        if (_identity(self.path.parent,stat.S_ISDIR)!=self._root_identity
                or _identity(self.path,stat.S_ISREG)!=self._db_identity):
            raise RuntimeError("owned fixture path changed")

    def _discard_reader(self):
        reader,self._reader=self._reader,None
        if reader is not None:
            reader.close()

    @contextmanager
    def _checked_reader(self):
        self._active()
        try:
            self._check_identity()
            if self._reader is None:
                self._reader=self._read_connection()
            reader=self._reader
            if reader.in_transaction:
                raise RuntimeError("owned fixture reader unexpectedly active")
            reader.execute("BEGIN")
            try:
                # The exact baseline guard order is retained. The next payload
                # query belongs to the same snapshot, not an earlier probe.
                if self._schema_snapshot(reader) != self._schema:
                    raise RuntimeError("unexpected fixture schema")
                self._stage_empty(reader)
                yield reader
                self._check_identity()
                reader.execute("COMMIT")
            except BaseException:
                if reader.in_transaction:
                    reader.execute("ROLLBACK")
                raise
            self._check_identity()
        except BaseException:
            # Even a failed query/stop/rollback cannot leak a snapshot into
            # the next probe. Reopen lazily on the next independently allowed read.
            self._discard_reader()
            raise

    def repair(self,i,staged):
        self._active()
        self._check_identity()
        # Inherit the exact original checked write / staging transaction.
        super().repair(i,staged)
        self._check_identity()

    def close(self):
        try:
            self._discard_reader()
        finally:
            super().close()
