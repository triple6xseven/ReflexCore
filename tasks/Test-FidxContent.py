"""Qualify explicitly selected local text content against an owned NTFS scan."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import re
import runpy
import stat
import time
from types import SimpleNamespace


def load_task(name):
    return SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name(name))))


native = load_task("Measure-FileIntelligence-Native.py")
refresh = load_task("Test-FidxRefresh.py")
fixture, wire = native.fixture, native.harness
TERMS = ["рефлекс", "карта"]
DAY_NS = 24 * 60 * 60 * 1_000_000_000


def frame(request):
    payload = json.dumps(request, ensure_ascii=False).encode("utf-8")
    return len(payload).to_bytes(4, "little") + payload


def content(workspace, candidate, snapshot, request):
    started = time.perf_counter()
    result = refresh.invoke(workspace, candidate, native.isolated_environment(workspace.profile),
                            "content", snapshot, frame(request))
    elapsed = (time.perf_counter() - started) * 1000
    return result, elapsed


def accepted(workspace, candidate, snapshot, request):
    result, elapsed = content(workspace, candidate, snapshot, request)
    fixture.require(result.returncode == 0, f"Bound text selection was refused: {result.stderr!r}")
    stream = io.BytesIO(result.stdout)
    reply = wire.read_frame(stream)
    fixture.require(reply and reply[0] == b"F" and wire.read_frame(stream) is None,
                    "Content response was not a single terminal frame")
    body = reply[1]
    fixture.require(set(body) == {"scope", "generation", "files", "skipped_before_date"}
                    and (body["scope"], body["generation"]) == (request["scope"], request["generation"]),
                    "Content output exposed unscoped fields or did not match the request")
    return body, elapsed


def refused(workspace, candidate, snapshot, request):
    result, _ = content(workspace, candidate, snapshot, request)
    fixture.require(result.returncode != 0 and not result.stdout and result.stderr,
                    "An invalid or changed source emitted a content payload")
    return result.stderr.decode("utf-8", errors="replace").strip()


def scan_snapshot(workspace, candidate, baseline):
    outcome = fixture.invoke(workspace, baseline, "scan", {"root": str(workspace.source)})
    scope = outcome["result"]
    export = workspace.root / "content-input.jsonl"
    workspace.owned(export)
    with export.open("xb") as stream:
        workspace.files[export] = fixture.identity(export, False)
        header = native.export_generation(workspace.db, scope, stream, hashlib.sha256(), bind_root=True)
    identity = refresh.directory_identity(workspace.source)
    fixture.require((header["volume"], header["root_binding"]["file_id"]) == identity
                    and header["root_binding"]["coverage"] == scope["coverage"],
                    "Source binding did not match the native scan")
    snapshot = workspace.root / "content-source.rcidx"
    build = native.build_snapshot(workspace, candidate, snapshot, workspace.profile, scope,
                                  frozen_export=export, sample_interval=0.005)
    fixture.require(build["fixture_export_sha256"] == fixture.sha256(export), "Frozen input digest changed")
    refresh.verify_header(snapshot, identity, {"complete": 1, "partial": 2}[scope["coverage"]])
    return scope, snapshot


def verify_files(response, expected, skipped):
    observed = {}
    for item in response["files"]:
        fixture.require(set(item) == {"id", "sha256", "terms", "matched"} and item["id"] not in observed,
                        "A content result exposed source material or duplicated a file")
        terms = {row["term"]: row["count"] for row in item["terms"]}
        fixture.require(len(terms) == len(item["terms"]) and set(terms).issubset(TERMS),
                        "Content output exposed terms beyond the bounded query")
        observed[item["id"]] = (item["sha256"], [terms.get(term, 0) for term in TERMS], item["matched"])
    fixture.require(observed == expected and response["skipped_before_date"] == skipped,
                    "Content counts, match status, date filtering or independently computed digests differ")


def qualify(workspace, candidate, baseline):
    nested = workspace.source / "notes"
    workspace.mkdir(nested)
    wide_key = "a" * 47 + "k"
    wide_word = "a" * 47 + "K"
    files = {
        "alpha.txt": "\ufeffРЕФЛЕКС рефлекс карта. Карта; рефлексы и картами.".encode(),
        "spare.md": "\ufeffРЕФЛЕКС рефлекс карта. Карта; рефлексы и картами.".encode(),
        "bravo.md": "Рефлексы и картами. Сторонняя тема.".encode(),
        "charlie.txt": f"Рефлекс и картами {wide_word} {wide_word}s".encode(),
        "earlier.txt": "Рефлекс и карта".encode(),
        "unselected.txt": b"\xff\xfe\xff",
        "invalid.txt": b"header\xfeinvalid",
        "binary.txt": b"header\x00binary",
        "large.txt": b"z" * (2 * 1024 * 1024),
        "wrong-extension.bin": b"ordinary ASCII",
    }
    for name, payload in files.items():
        workspace.write(workspace.source / name, payload)
    workspace.write(nested / "nested.txt", "Рефлекс карта".encode())
    earlier = workspace.source / "earlier.txt"
    now = time.time_ns()
    os.utime(fixture.long_path(earlier), ns=(now - 10 * DAY_NS,) * 2)
    original = fixture.source_witness(workspace.source)
    scope, snapshot = scan_snapshot(workspace, candidate, baseline)
    snapshot_identity = fixture.identity(snapshot, False), fixture.sha256(snapshot)
    indexed = fixture.page(workspace, baseline, scope, {}, limit=40)["result"]
    expected = fixture.metadata_baseline(workspace.source)
    fixture.require(fixture.validate_rows(indexed, workspace.source, expected, scope, 40) == set(expected),
                    "Native metadata rows did not match the independent filesystem fixture")
    rows = {row["name"]: row for row in indexed["rows"]}
    ids = {name: row["id"] for name, row in rows.items()}
    names = ("alpha.txt", "spare.md", "bravo.md", "charlie.txt", "earlier.txt", "nested.txt")
    wanted = {
        ids[name]: (fixture.sha256(nested / name if name == "nested.txt" else workspace.source / name),
                    counts, all(counts))
        for name, counts in zip(names, ([2, 2], [2, 2], [0, 0], [1, 0], [1, 1], [1, 1]))
    }
    request = {"scope": scope["id"], "generation": scope["generation"],
               "ids": [ids[name] for name in names], "terms": TERMS}
    result, elapsed = accepted(workspace, candidate, snapshot, request)
    verify_files(result, wanted, 0)
    fixture.require(wanted[ids["alpha.txt"]][0] == wanted[ids["spare.md"]][0],
                    "Duplicate-content fixture does not have identical digests")

    cutoff = (now - 3 * DAY_NS) // 1_000_000
    result, _ = accepted(workspace, candidate, snapshot, dict(request, modified_since_utc_ms=cutoff))
    verify_files(result, {key: value for key, value in wanted.items() if key != ids["earlier.txt"]}, 1)
    checks = workspace.report["checks"]
    checks["keyword_and_hash"] = {"selected_files": len(wanted),
                                  "matching_files": sum(fields[2] for fields in wanted.values()),
                                  "duplicate_content_verified": True,
                                  "one_shot_wall_ms": elapsed}
    wide, _ = accepted(workspace, candidate, snapshot,
                       dict(request, ids=[ids["charlie.txt"]], terms=[wide_key]))
    [hit] = wide["files"]
    fixture.require(hit["id"] == ids["charlie.txt"] and hit["matched"]
                    and hit["sha256"] == wanted[ids["charlie.txt"]][0]
                    and hit["terms"] == [{"term": wide_key, "count": 1}],
                    "Selected TXT content lost an equivalent wider whole word")
    checks["wider_source_spelling"] = True
    checks["cutoff_and_unselected"] = True

    for name in ("invalid.txt", "binary.txt", "large.txt", "wrong-extension.bin", "unselected.txt"):
        # A mixed request must not leak the response for an earlier valid file.
        checks[name] = refused(workspace, candidate, snapshot, dict(
            request, ids=[ids["alpha.txt"], ids[name]]))
    checks["unknown_id"] = refused(workspace, candidate, snapshot, dict(request, ids=[max(ids.values()) + 1]))
    checks["repeated_id"] = refused(workspace, candidate, snapshot, dict(
        request, ids=[ids["alpha.txt"], ids["alpha.txt"]]))
    checks["repeated_term"] = refused(workspace, candidate, snapshot, dict(request, terms=[TERMS[0], TERMS[0].upper()]))
    checks["wrong_generation"] = refused(workspace, candidate, snapshot, dict(
        request, generation=scope["generation"] + 1))
    checks["wrong_scope"] = refused(workspace, candidate, snapshot, dict(request, scope=scope["id"] + 1))

    corrupted = workspace.root / "corrupted-copy.rcidx"
    damaged = bytearray(snapshot.read_bytes())
    damaged[-1] ^= 1
    workspace.write(corrupted, damaged)
    checks["corrupted_snapshot"] = refused(workspace, candidate, corrupted, request)
    fixture.require("checksum" in checks["corrupted_snapshot"].lower(),
                    "Unrelated snapshot corruption was not rejected by full validation")
    fixture.require(fixture.source_witness(workspace.source) == original,
                    "Content inspection modified a fixture source before the controlled changes")

    # The current file is identical in bytes, identity, size and mtime.
    # An attribute-only change still invalidates the indexed witness.
    spare = workspace.source / "spare.md"
    workspace.owned(spare)
    before = fixture.entry_stat(spare)
    spare_digest = fixture.sha256(spare)
    fixture.require(fixture.identity(spare, False) == workspace.files[spare],
                    "Attribute control lost its owned file")
    os.chmod(fixture.long_path(spare), stat.S_IREAD)
    try:
        changed = fixture.entry_stat(spare)
        fixture.require(changed.st_file_attributes != before.st_file_attributes
                        and changed.st_mtime_ns == before.st_mtime_ns
                        and changed.st_size == before.st_size
                        and fixture.identity(spare, False) == workspace.files[spare]
                        and fixture.sha256(spare) == spare_digest,
                        "Attribute-only control changed another observation")
        checks["unchanged_bytes_metadata_change"] = refused(
            workspace, candidate, snapshot, dict(request, ids=[ids["alpha.txt"], ids["spare.md"]]))
    finally:
        fixture.require(fixture.identity(spare, False) == workspace.files[spare],
                        "Attribute control no longer owns its file")
        os.chmod(fixture.long_path(spare), stat.S_IREAD | stat.S_IWRITE)
    fixture.require(fixture.entry_stat(spare).st_file_attributes == before.st_file_attributes,
                    "Attribute control could not restore the witnessed original")
    # Linking after the snapshot must not let an external alias inherit a
    # row's authority. Even a mixed request must emit no partial result.
    alias = workspace.outside / "late-alias.md"
    workspace.hardlink(spare, alias)
    try:
        linked = fixture.entry_stat(spare)
        fixture.require(linked.st_nlink == 2 and linked.st_size == before.st_size
                        and linked.st_mtime_ns == before.st_mtime_ns
                        and linked.st_file_attributes == before.st_file_attributes
                        and fixture.sha256(alias) == spare_digest,
                        "Alias control changed indexed metadata rather than link membership")
        checks["late_hardlink_refused"] = refused(
            workspace, candidate, snapshot, dict(request, ids=[ids["alpha.txt"], ids["spare.md"]]))
        # Date filtering must not turn a changed selection into a valid skip.
        checks["late_hardlink_date_skip_refused"] = refused(
            workspace, candidate, snapshot, dict(request, ids=[ids["spare.md"]],
                                                  modified_since_utc_ms=now // 1_000_000 + 86_400_000))
    finally:
        workspace.delete(alias)
    result, _ = accepted(workspace, candidate, snapshot, request)
    verify_files(result, wanted, 0)
    checks["content_retry_after_restored_witness"] = True

    replaced = workspace.source / "alpha.txt"
    metadata = fixture.entry_stat(replaced)
    old_id = fixture.identity(replaced, False)
    workspace.move(replaced, workspace.outside / "former-alpha.txt")
    workspace.write(replaced, bytes([0x41]) * metadata.st_size)
    os.utime(fixture.long_path(replaced), ns=(metadata.st_atime_ns, metadata.st_mtime_ns))
    current = fixture.entry_stat(replaced)
    fixture.require((current.st_size, current.st_mtime_ns) == (metadata.st_size, metadata.st_mtime_ns)
                    and fixture.identity(replaced, False) != old_id,
                    "Same-size and same-modification-time replacement was not witnessed")
    after_replacement = fixture.source_witness(workspace.source)
    checks["same_size_replacement"] = refused(workspace, candidate, snapshot, dict(
        request, ids=[ids["alpha.txt"]]))
    fixture.require(fixture.source_witness(workspace.source) == after_replacement,
                    "Refusal changed the controlled replacement")

    retired = workspace.outside / "original-notes"
    refresh.move_root(workspace, nested, retired)
    # The junction points at the original parent and file. Identity-only
    # comparisons would otherwise accept the formerly selected content.
    fixture.require(workspace.junction(retired, nested), "Could not create the owned junction control")
    descendants, outside = fixture.source_witness(workspace.source), fixture.source_witness(workspace.outside)
    checks["redirected_ancestor"] = refused(workspace, candidate, snapshot, dict(
        request, ids=[ids["nested.txt"]]))
    fixture.require(fixture.source_witness(workspace.source) == descendants
                    and fixture.source_witness(workspace.outside) == outside
                    and (fixture.identity(snapshot, False), fixture.sha256(snapshot)) == snapshot_identity,
                    "A refused query changed the source, redirected target or original snapshot")
    workspace.report["scope"] = {"id": scope["id"], "generation": scope["generation"], "rows": indexed["total"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("--sha256", required=True, help="Expected exact content candidate digest")
    parser.add_argument("--baseline-sha256", default=native.BASELINE_SHA256,
                        help="Expected exact scanner digest")
    args = parser.parse_args()
    candidate, baseline = (path.resolve(strict=True) for path in (args.candidate, args.baseline))
    candidate_sha = args.sha256.lower()
    fixture.require(os.name == "nt" and re.fullmatch(r"[a-f0-9]{64}", candidate_sha),
                    "Use a bounded owned Windows fixture and a pinned candidate")
    baseline_sha = args.baseline_sha256.lower()
    pinned = [(candidate, candidate_sha), (baseline, baseline_sha)]
    fixture.require(all(fixture.sha256(path) == digest for path, digest in pinned),
                    "Candidate or qualified scanner does not match the pinned digest")
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.fidx_content.v1",
                            candidate_sha256=candidate_sha, baseline_sha256=baseline_sha,
                            harness_sha256=fixture.sha256(Path(__file__)))
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        qualify(workspace, candidate, baseline)
        fixture.require(all(fixture.sha256(path) == digest for path, digest in pinned),
                        "A pinned executable changed during the fixture")
        workspace.report["status"] = "passed"
    except BaseException as error:
        workspace.report.update(status="failed", failure=dict(type=type(error).__name__, message=str(error)))
        raise
    finally:
        workspace.persist()
        try:
            fixture.owned_worker_shutdown(workspace)
            workspace.cleanup()
        except BaseException as error:
            workspace.report.update(status="failed", cleanup=dict(removed=False, reason=str(error),
                                                                    retained=str(workspace.root)))
            raise
        finally:
            workspace.persist()


if __name__ == "__main__":
    main()
