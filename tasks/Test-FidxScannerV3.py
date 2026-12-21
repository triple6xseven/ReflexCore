"""Qualify two real Windows scans through the pinned FIDX v3 refresh command."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import time
from types import SimpleNamespace


def load_task(name):
    return SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name(name))))


native = load_task("Measure-FileIntelligence-Native.py")
refresh = load_task("Test-FidxRefresh.py")
fixture, wire = native.fixture, native.harness
FIDX_SHA256 = "0d8be0395011dd87cd17acb9b4a00b203f6697201d6da4c0ba3635314a4cef1e"
PAGE_SIZE = 200
WARM_PAIRS = 7


def scan_and_export(workspace, baseline, root_identity, expected_rows, generation):
    scan = fixture.invoke(workspace, baseline, "scan", {"root": str(workspace.source)})
    scope = scan["result"]
    fixture.require(scope["generation"] == generation and scope["coverage"] == "partial"
                    and scope["skipped"] >= 1, "The scanner scope generation or coverage is wrong")
    export = workspace.root / f"generation-{generation}.jsonl"
    workspace.owned(export)
    before = time.perf_counter()
    with export.open("xb") as stream:
        workspace.files[export] = fixture.identity(export, False)
        header = native.export_generation(workspace.db, scope, stream, hashlib.sha256(), bind_root=True)
    export_ms = (time.perf_counter() - before) * 1000
    fixture.require((header["volume"], header["root_binding"]["file_id"]) == root_identity
                    and header["root_binding"]["coverage"] == scope["coverage"]
                    and Path(header["root"]) == workspace.source and header["rows"] == len(expected_rows),
                    "The transaction export does not match the independent NTFS scope witness")
    report = {
        "scope": scope, "rows": header["rows"], "scan_wall_ms": scan["elapsed_ms"],
        "scan_cpu_ms": scan["cpu_ms"], "scan_peak_working_set_bytes": scan["peak_working_set_bytes"],
        "export_wall_ms": export_ms, "export": native.file_sizes([export])[export.name],
        "export_sha256": fixture.sha256(export),
        "sqlite_files": native.file_sizes(native.sqlite_files(workspace.db)),
    }
    fixture.require(report["scan_peak_working_set_bytes"] > 0 and
                    report["export"]["allocated_bytes"] is not None, "A required resource counter is missing")
    return scope, export, report


def factory(workspace, candidate, snapshot, profile):
    return lambda: native.SnapshotSession(workspace, candidate, snapshot, profile)


def verify_pages(workspace, baseline, open_snapshot, scope, expected_rows):
    seen = {}
    with open_snapshot() as reader:
        for index, offset in enumerate(range(0, len(expected_rows), PAGE_SIZE)):
            expected = fixture.page(workspace, baseline, scope, {}, offset=offset, limit=PAGE_SIZE)["result"]
            keys = fixture.validate_rows(expected, workspace.source, expected_rows, scope, PAGE_SIZE)
            fixture.require(keys.isdisjoint(seen) and
                            len(keys) == min(PAGE_SIZE, len(expected_rows) - offset),
                            "The native reference emitted a duplicate or incomplete page")
            seen.update((fixture.normalize_path(row["path"], workspace.source), row)
                        for row in expected["rows"])
            native.measure(reader, wire.query(scope, 1000 + index, offset=offset, limit=PAGE_SIZE), expected)
    fixture.require(seen.keys() == expected_rows.keys(), "The complete verified scan has missing or extra rows")
    return seen


def query_samples(workspace, baseline, open_snapshot, scope):
    filters = {"name": "resize-me.bin", "exact": True}
    expected = fixture.page(workspace, baseline, scope, filters)["result"]
    fixture.require(expected["total"] == 1, "Missing controlled measurement row")
    request = wire.query(scope, 2000, limit=30, **filters)
    arms = {"sqlite": lambda: wire.SearchSession(workspace, baseline), "fidx": open_snapshot}
    return request, expected, native.warm_series(arms, request, expected, WARM_PAIRS)


def modify_owned_source(workspace):
    inbox, archive = (workspace.source / name for name in ("inbox", "archive"))
    workspace.move(inbox / "replace-me.old", archive / "moved-renamed.old")
    workspace.write(inbox / "replace-me.old", b"second physical file")
    workspace.delete(inbox / "delete-me.old")
    workspace.overwrite(inbox / "resize-me.bin", b"new file size observed by NTFS")
    workspace.write(inbox / "created-by-fixture.txt", b"new independent entry")


def verify_changes(g1, g2):
    replacement, moved = "inbox/replace-me.old", "archive/moved-renamed.old"
    deleted, resized, created = "inbox/delete-me.old", "inbox/resize-me.bin", "inbox/created-by-fixture.txt"
    fixture.require(
        g1[replacement]["file_id"] and g1[replacement]["file_id"] == g2[moved]["file_id"]
        and g1[replacement]["file_id"] != g2[replacement]["file_id"]
        and g1[resized]["file_id"] and g1[resized]["file_id"] == g2[resized]["file_id"]
        and g1[resized]["size_bytes"] == 3 and g2[resized]["size_bytes"] == len(b"new file size observed by NTFS")
        and deleted in g1 and deleted not in g2 and created not in g1 and created in g2,
        "An expected NTFS rename, replacement, update, removal or creation was lost",
    )
    return {"moved_same_file_id": True, "replacement_new_file_id": True, "deleted": True,
            "created": True, "resized_same_file_id": [g1[resized]["size_bytes"], g2[resized]["size_bytes"]]}


def verify_live_overlap(workspace, candidate, profile, old, updated, export, request, expected,
                        next_request, next_expected, root_identity):
    # Withhold EOF after sending the actual frozen generation. The writer
    # cannot seal while EOF is held, even when the scope fits in its buffers.
    destination = workspace.root / "overlap-generation-2.rcidx"
    open_old = factory(workspace, candidate, old, profile)
    with open_old() as reader:
        native.measure(reader, dict(request, query_id=3000), expected)
        with refresh.recovery.paused_writer(
            workspace, candidate, destination, native.isolated_environment(profile),
            export.read_bytes(), previous=old, stage_minimum_bytes=0,
        ) as (child, stage, witness, exact, _):
            stage_info = refresh.recovery.info(witness, refresh.recovery.FILE_STANDARD_INFO,
                                               refresh.recovery.StandardInfo())
            during = native.measure(reader, dict(request, query_id=3001), expected)
            reader_counters, writer_counters = native.counters(reader.child), native.counters(child)
            fixture.require(child.poll() is None and not destination.exists()
                            and refresh.recovery.stage_identity(witness)[0] == exact,
                            "The old snapshot was not queried while the exact refresh was held")
            coexist = native.file_sizes([old, updated, export, *native.sqlite_files(workspace.db)])
            child.stdin.close()
            child.wait(timeout=20)
            if destination.exists():
                workspace.files[destination] = fixture.identity(destination, False)
            fixture.require(child.returncode == 0 and destination.exists() and not stage.exists(),
                            f"Actual generation did not publish after EOF: {child.stderr.read()!r}")
            after = native.measure(reader, dict(request, query_id=3002), expected)
            reader.request(dict(next_request, query_id=3003))
            wire.expect_refusal(reader)
    refresh.verify_header(destination, root_identity, 2)
    fixture.require(fixture.sha256(destination) == fixture.sha256(updated),
                    "Held and normal refreshes produced different snapshot bytes")
    with factory(workspace, candidate, destination, profile)() as reader:
        native.measure(reader, dict(next_request, query_id=3004), next_expected)
    return {
        "old_query_during": during, "old_query_after": after, "old_refused_generation_2": True,
        "same_new_snapshot_sha256": fixture.sha256(destination), "stage_file_identity": exact,
        "stage_at_barrier": {"logical_bytes": stage_info.length, "allocated_bytes": stage_info.allocation},
        "reader_at_barrier": reader_counters, "writer_at_barrier": writer_counters,
        "other_files_at_barrier": coexist,
        "timing_boundary": "Held input is a correctness witness, separate from the measured normal refresh",
    }


def check_full_checksum(workspace, candidate, profile, snapshot, request):
    path = workspace.root / "corrupted-copy.rcidx"
    data = bytearray(snapshot.read_bytes())
    # Last name-key bytes are beyond the exact result being queried.
    data[-1] ^= 1
    workspace.write(path, data)
    payload = json.dumps(request).encode("utf-8")
    result = refresh.invoke(workspace, candidate, native.isolated_environment(profile),
                            "serve", path, len(payload).to_bytes(4, "little") + payload)
    fixture.require(result.returncode != 0 and not result.stdout and b"checksum" in result.stderr.lower(),
                    "Unrelated payload corruption was not refused before the exact-name response")
    return result.stderr.decode("utf-8").strip()


def qualify(workspace, candidate, baseline, file_count):
    fixture.require(fixture.generate_fixture(workspace, file_count), "Could not create the owned junction")
    outside = fixture.source_witness(workspace.outside)
    identity = refresh.directory_identity(workspace.source)
    profile = workspace.root / "fidx"
    workspace.mkdir(profile)
    phases = {}
    workspace.report["generations"] = phases
    old_witness = fixture.source_witness(workspace.source)
    observed1 = fixture.metadata_baseline(workspace.source)
    scope1, export1, phases["1"] = scan_and_export(workspace, baseline, identity, observed1, 1)
    old = workspace.root / "generation-1.rcidx"
    phases["1"]["build"] = native.build_snapshot(
        workspace, candidate, old, profile, scope1, frozen_export=export1, sample_interval=0.005)
    refresh.verify_header(old, identity, 2)
    old_stamp = fixture.identity(old, False), fixture.sha256(old)
    open_old = factory(workspace, candidate, old, profile)
    rows1 = verify_pages(workspace, baseline, open_old, scope1, observed1)
    request1, exact1, phases["1"]["warm_resize_query"] = query_samples(workspace, baseline, open_old, scope1)
    fixture.require(fixture.source_witness(workspace.source) == old_witness,
                    "Generation 1 collection modified its source")

    fixture.require(phases["1"]["build"]["fixture_export_sha256"] == phases["1"]["export_sha256"],
                    "Writer did not consume the exact first export")
    workspace.delete(export1)
    modify_owned_source(workspace)
    new_witness = fixture.source_witness(workspace.source)
    observed2 = fixture.metadata_baseline(workspace.source)
    scope2, export2, phases["2"] = scan_and_export(workspace, baseline, identity, observed2, 2)
    fixture.require(scope2["id"] == scope1["id"], "Refresh acquired the wrong scope identifier")
    updated = workspace.root / "generation-2.rcidx"
    with open_old() as reader:
        native.measure(reader, dict(request1, query_id=2500), exact1)
        phases["2"]["refresh"] = native.build_snapshot(
            workspace, candidate, updated, profile, scope2, frozen_export=export2,
            previous=old, sample_interval=0.005)
        native.measure(reader, dict(request1, query_id=2501), exact1)
    refresh.verify_header(updated, identity, 2)
    open_new = factory(workspace, candidate, updated, profile)
    rows2 = verify_pages(workspace, baseline, open_new, scope2, observed2)
    request2, exact2, phases["2"]["warm_resize_query"] = query_samples(workspace, baseline, open_new, scope2)
    workspace.report["checks"].update(full_ordered_row_parity=[len(rows1), len(rows2)],
                                      actual_changes=verify_changes(rows1, rows2))
    fixture.require(phases["2"]["refresh"]["fixture_export_sha256"] == phases["2"]["export_sha256"],
                    "Writer did not consume the exact second export")
    workspace.report["checks"]["live_old_reader"] = verify_live_overlap(
        workspace, candidate, profile, old, updated, export2, request1, exact1, request2, exact2, identity)
    workspace.report["checks"]["full_validation"] = check_full_checksum(workspace, candidate, profile, updated, request2)
    fixture.require((fixture.identity(old, False), fixture.sha256(old)) == old_stamp
                    and fixture.source_witness(workspace.source) == new_witness
                    and fixture.source_witness(workspace.outside) == outside,
                    "A scan, import or search modified a source or the previous snapshot")
    workspace.report["checks"]["old_file_unchanged"] = dict(sha256=old_stamp[1], file_identity=old_stamp[0])
    workspace.report["checks"]["generated_source_preserved"] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("--files", type=int, default=2400)
    args = parser.parse_args()
    candidate, baseline = (path.resolve(strict=True) for path in (args.candidate, args.baseline))
    fixture.require(os.name == "nt" and 240 <= args.files <= 6000, "Use a bounded owned Windows fixture")
    pinned = [(candidate, FIDX_SHA256), (baseline, native.BASELINE_SHA256)]
    fixture.require(all(fixture.sha256(path) == digest for path, digest in pinned),
                    "Use the exact v153 FIDX and qualified v144 scanner")
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.fidx_scanner_v3.v1",
                            generated_regular_files=args.files, candidate_sha256=FIDX_SHA256,
                            baseline_sha256=native.BASELINE_SHA256, harness_sha256=fixture.sha256(Path(__file__)))
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        qualify(workspace, candidate, baseline, args.files)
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
