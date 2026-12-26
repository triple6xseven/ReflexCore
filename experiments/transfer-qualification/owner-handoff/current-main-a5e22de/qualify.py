"""Rebase only the verified owner handoff onto a new current-source archive.

Read-only with respect to the input repository. No branch, index, runtime,
installer or deployment is changed. The new output is a qualification
candidate, not an accepted production revision.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import stat
import subprocess
import tarfile

THUMB = "src/batch/shelf/inventory/thumbnail.rs"
EXTRA = [
    ("resource-audit-86a7f61/png-thumbnail/streamed-png-thumbnail.patch",
     "1d19ce0a3f09e9b5e58c92aa76cd51084f4f51bd616cf5eee93622ec6faefcfa"),
    ("resource-audit-86a7f61/shelf-wire-followup/shelf-wire-budget.patch",
     "703266e45f9a051774480b264d8f34567dc27cdb697ae56edef2e2e35d264b46"),
]

def digest(data):
    return hashlib.sha256(data).hexdigest()

def validate_headers(raw, paths):
    # Check every old and new header: deletion /dev/null, additions, rename
    # or unlisted paths must not be hidden by an only-+++ regex.
    old = re.findall(rb"^--- (.+?)\r?$", raw, re.M)
    new = re.findall(rb"^\+\+\+ (.+?)\r?$", raw, re.M)
    for p in paths:
        parsed = PurePosixPath(p)
        if (not re.fullmatch(r"[a-zA-Z0-9_./-]+", p) or parsed.is_absolute()
                or ".." in parsed.parts or str(parsed) != p):
            raise ValueError(f"Unsafe path: {p}")
    if old != [b"a/" + p.encode() for p in paths]:
        raise ValueError("Unexpected old path set")
    if new != [b"b/" + p.encode() for p in paths]:
        raise ValueError("Unexpected new path set")

def snapshot(root):
    files = {}
    for directory, dirs, names in os.walk(root, followlinks=False):
        for name in sorted(dirs + names):
            p = Path(directory) / name
            mode = p.lstat().st_mode
            rel = p.relative_to(root).as_posix()
            if stat.S_ISLNK(mode):
                files[rel] = ("link", os.readlink(p))
            elif stat.S_ISREG(mode):
                files[rel] = (stat.S_IMODE(mode), digest(p.read_bytes()))
            elif not stat.S_ISDIR(mode):
                raise ValueError(f"Unexpected filesystem object: {rel}")
    return files

def plan(root, include_thumbnail):
    manifest = json.loads((root / "integration-series-876a17c/series.json").read_text())
    patches = manifest["patches"]
    files = manifest["files"]
    if include_thumbnail:
        t = json.loads((Path(__file__).parent / "endpoints.json").read_text())["thumbnail"]
        files[THUMB] = {k: t[k] for k in ("before_sha256", "after_sha256")}
        patches += [{"path": p, "sha256": sha, "paths": [THUMB]} for p, sha in EXTRA]
    seen = set()
    for entry in patches:
        raw = (root / entry["path"]).read_bytes()
        if digest(raw) != entry["sha256"]:
            raise ValueError("Patch hash changed: " + entry["path"])
        validate_headers(raw, entry["paths"])
        seen.update(entry["paths"])
    if seen != set(files):
        raise ValueError("Manifest path union mismatch")
    return patches, files

def qualify(repo, ref, out, handoff, include_thumbnail=False):
    patches, files = plan(handoff, include_thumbnail)
    pinned = subprocess.check_output(
        ["git", "-C", str(repo), "rev-parse", "--verify", ref + "^{commit}"],
        text=True).strip()
    # git apply must not discover any enclosing checkout.
    if subprocess.run(["git", "-C", str(out.parent), "rev-parse", "--git-dir"],
                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
        raise ValueError("Choose output outside any Git repository")
    out.mkdir(parents=False, exist_ok=False)
    try:
        # Archive the actual requested source revision, never the older
        # qualification base stored in series.json.
        with subprocess.Popen(["git", "-C", str(repo), "archive", pinned],
                              stdout=subprocess.PIPE) as archive:
            with tarfile.open(fileobj=archive.stdout, mode="r|") as tf:
                tf.extractall(out, filter="data")
            archive.stdout.close()
            if archive.wait() != 0:
                raise RuntimeError("git archive failed")
        before = snapshot(out)
        for path, hashes in files.items():
            value = before.get(path)
            if value is None or value[0] == "link" or value[1] != hashes["before_sha256"]:
                raise ValueError("Input changed; owner reconciliation required: " + path)
        for entry in patches:
            patch = str(handoff / entry["path"])
            subprocess.run(["git", "apply", "--check", patch], cwd=out, check=True)
            subprocess.run(["git", "apply", patch], cwd=out, check=True)
        after = snapshot(out)
        changed = {p for p in before.keys() | after.keys() if before.get(p) != after.get(p)}
        if changed != set(files):
            raise ValueError("Unexpected actual diff: " + repr(sorted(changed ^ set(files))))
        for p, hashes in files.items():
            if before[p][0] != after[p][0] or after[p][1] != hashes["after_sha256"]:
                raise ValueError("Output changed: " + p)
        return {"source_revision": pinned, "patch_count": len(patches),
                "changed_paths": sorted(changed), "before_after_verified": True,
                "native_windows_accepted": False}
    except BaseException:
        shutil.rmtree(out)
        raise

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--ref", required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--handoff-root", type=Path, default=Path(__file__).resolve().parent.parent)
    parser.add_argument("--include-thumbnail", action="store_true")
    args = parser.parse_args()
    print(json.dumps(qualify(args.repo.resolve(), args.ref, args.out.resolve(),
                             args.handoff_root.resolve(), args.include_thumbnail), indent=2))

if __name__ == "__main__":
    main()
