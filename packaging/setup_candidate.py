"""Seal/check the extracted, hosted Windows Setup candidate. Never runs the EXE."""
import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

EXE = "ReflexCore-Setup-win-x64.exe"
SUMS = "SHA256SUMS.txt"
RECEIPT = "qualification.json"
SCHEMA = "reflexcore.windows-setup-candidate.v1"
VERSION = r"[0-9]+\.[0-9]+\.[0-9]+-(?:alpha|beta)\.[0-9]+-windows\.[1-9][0-9]*"
DIGEST = r"[0-9a-f]{64}"
RUN = r"[1-9][0-9]{0,18}/[1-9][0-9]{0,18}"


def check(ok, message):
    if not ok:
        raise ValueError(message)


def field(value, pattern, label):
    check(isinstance(value, str) and len(value) <= 128 and re.fullmatch(pattern, value),
          f"Invalid {label}")
    return value


def bounded(path, limit):
    with path.open("rb") as f:
        data = f.read(limit + 1)
    check(len(data) <= limit, f"Oversize {path.name}")
    return data


def package_files(root, sealed):
    expected = {EXE, SUMS} | ({RECEIPT} if sealed else set())
    found = set()
    for path in root.iterdir():
        check(path.name in expected and not path.is_symlink() and path.is_file(),
              "Unexpected candidate directory entry")
        found.add(path.name)
    check(found == expected, "Incomplete candidate directory")


def payload(root):
    listing = bounded(root / SUMS, 256)
    m = re.fullmatch(rb"([0-9a-f]{64})  " + re.escape(EXE.encode()) + rb"(?:\r?\n)?", listing)
    check(m, "Invalid candidate checksum inventory")
    digest = hashlib.sha256()
    size = 0
    with (root / EXE).open("rb") as f:
        while block := f.read(1024 * 1024):
            digest.update(block)
            size += len(block)
    check(size > 0 and digest.hexdigest() == m[1].decode(), "Installer checksum mismatch")
    return {"name": EXE, "size": size, "sha256": digest.hexdigest()}


def identity(revision, version, runtime_run, setup_run, baseline_ver, baseline_sum):
    check(version != baseline_ver, "Baseline and candidate versions must differ")
    return {"schema": SCHEMA, "revision": field(revision, r"[0-9a-f]{40}", "revision"),
            "version": field(version, VERSION, "version"),
            "windows_runtime": field(runtime_run, RUN, "runtime run/attempt"),
            "windows_setup": field(setup_run, RUN, "Setup run/attempt"),
            "upgrade_from": {"version": field(baseline_ver, VERSION, "baseline version"),
                             "sha256": field(baseline_sum, DIGEST, "baseline checksum")}}


def seal(root, revision, version, runtime_run, setup_run, baseline_version, baseline_sha256, tested_sha256):
    package_files(root, False)
    item = identity(revision, version, runtime_run, setup_run, baseline_version, baseline_sha256)
    item["installer"] = payload(root)
    check(item["installer"]["sha256"] == tested_sha256, "Installer changed after qualification")
    # Exclusive: never replace an earlier receipt. A write failure fails the
    # workflow before upload; an incomplete file fails independent readback.
    with (root / RECEIPT).open("x", encoding="utf-8", newline="\n") as f:
        json.dump(item, f, sort_keys=True, indent=2)
        f.write("\n")


def unique(pairs):
    result = {}
    for key, value in pairs:
        check(key not in result, "Duplicate receipt field")
        result[key] = value
    return result


def verify(root, revision, version, setup_run, runtime_run=None, expected_sha256=None):
    package_files(root, True)
    item = json.loads(bounded(root / RECEIPT, 4096).decode("utf-8"), object_pairs_hook=unique)
    check(isinstance(item, dict) and isinstance(item.get("upgrade_from"), dict), "Invalid receipt")
    baseline = item["upgrade_from"]
    expected = identity(revision, version, runtime_run or item.get("windows_runtime"), setup_run,
                        baseline.get("version"), baseline.get("sha256"))
    expected["installer"] = payload(root)
    # Compare canonical JSON to distinguish booleans/floats from byte counts.
    check(json.dumps(item, sort_keys=True) == json.dumps(expected, sort_keys=True),
          "Candidate receipt, requested build or installer bytes do not match")
    if expected_sha256 is not None:
        check(expected_sha256 == expected["installer"]["sha256"], "Independent checksum mismatch")
    return expected["installer"]["sha256"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="action", required=True)
    for mode in ("seal", "verify"):
        p = modes.add_parser(mode)
        p.add_argument("directory", type=Path)
        for arg in ("revision", "version", "setup-run"):
            p.add_argument("--" + arg, required=True)
        p.add_argument("--runtime-run", required=(mode == "seal"))
        if mode == "seal":
            for arg in ("baseline-version", "baseline-sha256", "tested-sha256"):
                p.add_argument("--" + arg, required=True)
        else:
            p.add_argument("--expected-sha256")
    args = vars(parser.parse_args())
    mode, root = args.pop("action"), args.pop("directory")
    if mode == "seal":
        seal(root, **args)
    else:
        print(verify(root, **args))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, RecursionError) as error:
        sys.exit(f"Candidate refused: {error}")
