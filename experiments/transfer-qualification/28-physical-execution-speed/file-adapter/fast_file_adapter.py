"""Owned-file fixture adapter: one no-symlink root walk on Linux x86_64.

No leaf-operation, identity, layout, byte-reading, write, or verifier changes.
This prototype does not implement durability/fsync or claim production Windows
support. The original component walk remains the portable fallback.
"""
import ctypes
import errno
import os
import platform
import sys
from file_adapter import FileAdapter

# Linux x86_64 UAPI: asm/unistd_64.h and linux/openat2.h.
# Do not assume syscall numbers on unqualified architectures/ABIs.
_SYS_OPENAT2 = 437
_AT_FDCWD = -100
_RESOLVE_NO_SYMLINKS = 0x04
_SUPPORTED = (sys.platform == "linux" and platform.machine() == "x86_64"
              and ctypes.sizeof(ctypes.c_void_p) == 8)

class _How(ctypes.Structure):
    _fields_ = [("flags", ctypes.c_uint64), ("mode", ctypes.c_uint64),
                ("resolve", ctypes.c_uint64)]

_lib = ctypes.CDLL(None, use_errno=True) if _SUPPORTED else None
_syscall = getattr(_lib, "syscall", None) if _lib is not None else None
if _syscall is not None:
    _syscall.restype = ctypes.c_long

def _openat2(encoded):
    how = _How(os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC,
               0, _RESOLVE_NO_SYMLINKS)
    fd = _syscall(ctypes.c_long(_SYS_OPENAT2), ctypes.c_int(_AT_FDCWD),
                  ctypes.c_char_p(encoded), ctypes.byref(how),
                  ctypes.c_size_t(ctypes.sizeof(how)))
    if fd < 0:
        n = ctypes.get_errno()
        raise OSError(n, os.strerror(n), os.fsdecode(encoded))
    return int(fd)

class FastFileAdapter(FileAdapter):
    @staticmethod
    def _open_root(root):
        if _syscall is None:
            return FileAdapter._open_root(root)
        encoded = os.fsencode(root)
        # Python os.open rejects embedded NUL. C APIs must not silently truncate.
        if b"\0" in encoded:
            raise ValueError("embedded null byte")
        # Component walk can open paths exceeding Linux's whole-path syscall
        # input limit. Preserve that existing behavior without weakening flags.
        if len(encoded) >= 4096:
            return FileAdapter._open_root(root)
        try:
            return _openat2(encoded)
        except OSError as err:
            # Absent kernel syscall only. Do not retry denied, symlink, invalid,
            # missing or racing paths with another resolution implementation.
            if err.errno != errno.ENOSYS:
                raise
            return FileAdapter._open_root(root)
