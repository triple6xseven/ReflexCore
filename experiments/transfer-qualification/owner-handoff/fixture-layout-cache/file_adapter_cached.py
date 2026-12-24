"""Owned-file adapter for the frozen storage repair experiment.

POSIX fixture only, not a production filesystem authority or a durability test.
All caller data is synthetic; the caller owns the existing empty workspace and
its cleanup. Fresh leaf reads, never cached byte labels, are the observations.
"""
from pathlib import Path
import os
import stat


class FileAdapter:
    MIN_RECORDS = 8
    MAX_RECORDS = 16
    PAYLOAD_BYTES = 64

    def __init__(self, root: Path, expected: list[bytes], current: list[bytes]):
        if not isinstance(root, Path) or root.anchor != "/" or len(root.parts) < 2:
            raise ValueError("expected an absolute, non-root POSIX workspace")
        if ".." in root.parts:
            raise ValueError("parent traversal is not a workspace")
        if not isinstance(expected, list) or not isinstance(current, list):
            raise ValueError("expected two bounded byte lists")
        if len(expected) != len(current) or not self.MIN_RECORDS <= len(expected) <= self.MAX_RECORDS:
            raise ValueError("expected 8–16 paired records")
        if any(type(value) is not bytes or len(value) != self.PAYLOAD_BYTES
               for records in (expected, current) for value in records):
            raise ValueError("expected exact 64-byte generated records")
        self._root = root
        self._count = len(expected)
        self._source_names = tuple(f"source-{i:02}.bin" for i in range(self._count))
        self._output_names = tuple(f"output-{i:02}.bin" for i in range(self._count))
        self._expected_layout = frozenset(self._source_names + self._output_names)
        self._fd = self._open_root(root)
        try:
            self._root_id = self._identity(os.fstat(self._fd))
            root_info = os.fstat(self._fd)
            if root_info.st_uid != os.geteuid() or root_info.st_mode & 0o022:
                raise ValueError("workspace must be owned and not group/world writable")
            if self._layout():
                raise ValueError("workspace must be newly empty")
            self._source_ids = []
            self._output_ids = []
            for i, (src, dst) in enumerate(zip(expected, current)):
                self._source_ids.append(self._create(self._source_name(i), src))
                self._output_ids.append(self._create(self._output_name(i), dst))
            self._check_layout()
        except BaseException:
            self.close()
            raise

    @staticmethod
    def _identity(info: os.stat_result) -> tuple[int, int]:
        return info.st_dev, info.st_ino

    @staticmethod
    def _open_root(root: Path) -> int:
        # Component-by-component; no symlink resolution at any ancestor.
        flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
        fd = os.open("/", flags)
        try:
            for name in root.parts[1:]:
                next_fd = os.open(name, flags, dir_fd=fd)
                os.close(fd)
                fd = next_fd
            return fd
        except BaseException:
            os.close(fd)
            raise

    def _source_name(self, i: int) -> str:
        return self._source_names[i]

    def _output_name(self, i: int) -> str:
        return self._output_names[i]

    def _check_open(self) -> None:
        if self._fd is None:
            raise ValueError("adapter is closed")

    def _check_index(self, i: int) -> None:
        self._check_open()
        if type(i) is not int or not 0 <= i < self._count:
            raise ValueError("record index is out of bounds")

    def _layout(self) -> set[str]:
        self._check_open()
        names = set()
        # Even unexpected extra directory entries cannot expand a scan without bound.
        with os.scandir(self._fd) as entries:
            for entry in entries:
                names.add(entry.name)
                if len(names) > 2 * self._count:
                    raise ValueError("unexpected workspace entries")
        return names

    def _check_layout(self) -> None:
        self._check_open()
        witness = self._open_root(self._root)
        try:
            if self._identity(os.fstat(witness)) != self._root_id:
                raise ValueError("workspace path changed")
        finally:
            os.close(witness)
        if self._layout() != self._expected_layout:
            raise ValueError("workspace layout changed")

    @staticmethod
    def _write_all(fd: int, data: bytes) -> None:
        buff = memoryview(data)
        while buff:
            count = os.write(fd, buff)
            if count <= 0:
                raise OSError("incomplete record write")
            buff = buff[count:]

    @staticmethod
    def _regular(info: os.stat_result) -> bool:
        return stat.S_ISREG(info.st_mode) and info.st_nlink == 1

    def _stat_record(self, name: str, identity: tuple[int, int]) -> os.stat_result:
        info = os.stat(name, dir_fd=self._fd, follow_symlinks=False)
        if not self._regular(info) or self._identity(info) != identity:
            raise ValueError("unexpected record identity or file type")
        return info

    def _open_record(self, name: str, identity: tuple[int, int], write: bool = False) -> int:
        self._stat_record(name, identity)
        flags = (os.O_WRONLY if write else os.O_RDONLY) | os.O_NOFOLLOW | os.O_NONBLOCK
        fd = os.open(name, flags, dir_fd=self._fd)
        try:
            info = os.fstat(fd)
            if not self._regular(info) or self._identity(info) != identity:
                raise ValueError("record changed during open")
            return fd
        except BaseException:
            os.close(fd)
            raise

    def _create(self, name: str, data: bytes) -> tuple[int, int]:
        flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW
        fd = os.open(name, flags, 0o600, dir_fd=self._fd)
        try:
            info = os.fstat(fd)
            if not self._regular(info):
                raise ValueError("unexpected created file")
            self._write_all(fd, data)
            identity = self._identity(info)
        finally:
            os.close(fd)
        self._stat_record(name, identity)
        return identity

    def _read(self, name: str, identity: tuple[int, int]) -> bytes:
        fd = self._open_record(name, identity)
        try:
            # At most 65 bytes are read. A short in-place tamper is observable,
            # and an oversized foreign record cannot become an unbounded read.
            data = bytearray()
            while len(data) <= self.PAYLOAD_BYTES:
                chunk = os.read(fd, self.PAYLOAD_BYTES + 1 - len(data))
                if not chunk:
                    break
                data.extend(chunk)
            if len(data) > self.PAYLOAD_BYTES:
                raise ValueError("record exceeds the fixture byte bound")
        finally:
            os.close(fd)
        self._stat_record(name, identity)
        return bytes(data)

    def probe(self, i: int) -> bool:
        self._check_index(i)
        self._check_layout()
        source = self._read(self._source_name(i), self._source_ids[i])
        output = self._read(self._output_name(i), self._output_ids[i])
        return source == output

    def repair(self, i: int, staged: bool) -> None:
        self._check_index(i)
        if type(staged) is not bool:
            raise ValueError("staged must be a bool")
        self._check_layout()
        source = self._read(self._source_name(i), self._source_ids[i])
        if len(source) != self.PAYLOAD_BYTES:
            raise ValueError("source is not the expected fixture length")
        name, identity = self._output_name(i), self._output_ids[i]
        if not staged:
            fd = self._open_record(name, identity, write=True)
            try:
                if os.fstat(fd).st_size > self.PAYLOAD_BYTES:
                    raise ValueError("output exceeds the fixture byte bound")
                # Direct repair changes the existing file object, with no rename.
                os.ftruncate(fd, 0)
                self._write_all(fd, source)
            finally:
                os.close(fd)
            self._stat_record(name, identity)
            return

        # Stage a fresh regular file and commit to the same owned output name.
        if self._stat_record(name, identity).st_size > self.PAYLOAD_BYTES:
            raise ValueError("output exceeds the fixture byte bound")
        stage = f".stage-{i:02}.tmp"
        staged_identity = self._create(stage, source)
        try:
            self._stat_record(name, identity)
            self._stat_record(stage, staged_identity)
            os.replace(stage, name, src_dir_fd=self._fd, dst_dir_fd=self._fd)
            self._stat_record(name, staged_identity)
            self._output_ids[i] = staged_identity
        finally:
            # On failure only delete our own stage, never a new foreign entry.
            try:
                self._stat_record(stage, staged_identity)
            except (FileNotFoundError, ValueError):
                pass
            else:
                os.unlink(stage, dir_fd=self._fd)

    def read_current(self) -> list[bytes]:
        self._check_layout()
        return [self._read(self._output_name(i), identity)
                for i, identity in enumerate(self._output_ids)]

    def read_source(self) -> list[bytes]:
        self._check_layout()
        return [self._read(self._source_name(i), identity)
                for i, identity in enumerate(self._source_ids)]

    def close(self) -> None:
        if self._fd is not None:
            fd, self._fd = self._fd, None
            os.close(fd)
