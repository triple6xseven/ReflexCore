"""Atomic tensor checkpoint and bounded, content-verified recovery."""
import hashlib
import json
import os
from pathlib import Path
import tempfile

LIMIT = 16 * 1024**2


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read(torch, pointer, recipe):
    if not pointer.exists():
        return None
    if pointer.stat().st_size > 512:
        raise ValueError("oversized checkpoint pointer")
    record = json.loads(pointer.read_bytes())
    sha = record["sha256"]
    if (set(record) != {"recipe","sha256","step"} or record["recipe"] != recipe or len(sha) != 64
            or any(c not in "0123456789abcdef" for c in sha)):
        raise ValueError("checkpoint pointer identity")
    path = pointer.with_name(f"{pointer.stem}.{sha}.pt")
    if not 0 < path.stat().st_size <= LIMIT or digest(path) != sha:
        raise ValueError("checkpoint content mismatch")
    state = torch.load(path, weights_only=True, map_location="cpu")
    if state["recipe"] != recipe or state["step"] != record["step"]:
        raise ValueError("checkpoint state identity")
    return state


def save(torch, pointer, state):
    with tempfile.NamedTemporaryFile(dir=pointer.parent,delete=False,suffix=".pending") as stream:
        tmp = Path(stream.name)
    manifest_tmp = tmp.with_suffix(".json.pending")
    try:
        with tmp.open("wb") as stream:
            torch.save(state,stream)
            stream.flush()
            os.fsync(stream.fileno())
        if tmp.stat().st_size > LIMIT:
            raise ValueError("checkpoint retention bound exceeded")
        sha = digest(tmp)
        blob = pointer.with_name(f"{pointer.stem}.{sha}.pt")
        os.replace(tmp,blob)
        record = {"recipe":state["recipe"],"step":state["step"],"sha256":sha}
        with manifest_tmp.open("wb") as stream:
            stream.write(json.dumps(record,separators=(",",":")).encode())
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(manifest_tmp,pointer)
        # One writer holds the native heavy slot. Only unreferenced blobs with
        # this recipe's exact basename and digest syntax belong to this chain.
        for old in pointer.parent.glob(f"{pointer.stem}.*.pt"):
            parts = old.name.rsplit(".",2)
            if (old != blob and len(parts)==3 and parts[0]==pointer.stem and len(parts[1])==64
                    and all(c in "0123456789abcdef" for c in parts[1])):
                old.unlink()
    finally:
        tmp.unlink(missing_ok=True)
        manifest_tmp.unlink(missing_ok=True)
