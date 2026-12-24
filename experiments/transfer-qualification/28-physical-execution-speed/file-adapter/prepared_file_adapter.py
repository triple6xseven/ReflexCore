"""Portable fixture optimization: precompute immutable layout names; no IO elision.

The owned root is still checked using the original no-follow component walk on
each operation. The exact expected-name set is fixed by the admitted record
count and the adapter's own static name scheme. All actual filesystem entries,
record identities and contents are checked afresh. No cached observations.
"""
import os
from file_adapter import FileAdapter

_SOURCE=tuple(FileAdapter._source_name(i) for i in range(FileAdapter.MAX_RECORDS))
_OUTPUT=tuple(FileAdapter._output_name(i) for i in range(FileAdapter.MAX_RECORDS))
_EXPECTED={n:frozenset(_SOURCE[:n]+_OUTPUT[:n])
           for n in range(FileAdapter.MIN_RECORDS,FileAdapter.MAX_RECORDS+1)}

class PreparedLayoutFileAdapter(FileAdapter):
    @staticmethod
    def _source_name(i):
        if type(i) is int and 0<=i<len(_SOURCE):
            return _SOURCE[i]
        return FileAdapter._source_name(i)
    @staticmethod
    def _output_name(i):
        if type(i) is int and 0<=i<len(_OUTPUT):
            return _OUTPUT[i]
        return FileAdapter._output_name(i)

    def _check_layout(self):
        self._check_open()
        witness=self._open_root(self._root)
        try:
            if self._identity(os.fstat(witness))!=self._root_id:
                raise ValueError("workspace path changed")
        finally:
            os.close(witness)
        if self._layout()!=_EXPECTED[self._count]:
            raise ValueError("workspace layout changed")

    def _read(self,name,identity):
        fd=self._open_record(name,identity)
        try:
            # Typical generated leaf: exactly 64 bytes returned, then EOF.
            # Keep the second read and all partial-read/oversize behavior. The
            # original common path copied bytes -> bytearray -> bytes. Here
            # only partial reads concatenate, with the same 65-byte total cap.
            data=os.read(fd,self.PAYLOAD_BYTES+1)
            while data and len(data)<=self.PAYLOAD_BYTES:
                chunk=os.read(fd,self.PAYLOAD_BYTES+1-len(data))
                if not chunk:
                    break
                data+=chunk
            if len(data)>self.PAYLOAD_BYTES:
                raise ValueError("record exceeds the fixture byte bound")
        finally:
            os.close(fd)
        self._stat_record(name,identity)
        return data
