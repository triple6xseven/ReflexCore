"""Verify committed FIDX observation pairs using an owned NTFS scan."""

import argparse
from contextlib import closing
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import runpy
import sqlite3
import time
from types import SimpleNamespace


def load_task(name):
    return SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name(name))))


native = load_task("Measure-FileIntelligence-Native.py")
refresh = load_task("Test-FidxRefresh.py")
fixture = native.fixture


def scan(workspace, baseline, root, generation, coverage):
    oracle = fixture.metadata_baseline(root)
    source = fixture.source_witness(root)
    lower_ms = time.time_ns() // 1_000_000
    snapshot = fixture.invoke(workspace, baseline, "scan", {"root": str(root)})["result"]
    upper_ms = time.time_ns() // 1_000_000
    fixture.require(snapshot["generation"] == generation and snapshot["coverage"] == coverage,
                    "Unexpected scanner generation or coverage")
    observed = snapshot["scanned_utc_ms"]
    fixture.require(lower_ms <= observed <= upper_ms, "Observation time fell outside the scanner process window")

    # The scanner is the only writer to this private fixture. Both readers
    # select the same immutable committed generation explicitly.
    with closing(sqlite3.connect(workspace.db.as_uri() + "?mode=ro", uri=True)) as database:
        database.execute("BEGIN")
        persisted = database.execute(
            "SELECT root, root_volume, root_file, coverage, scanned_ms FROM scope "
            "WHERE id=? AND generation=?", (snapshot["id"], generation),
        ).fetchone()
        volume, root_id = refresh.directory_identity(root)
        fixture.require(persisted == (str(root), volume, root_id, coverage, observed),
                        "The committed timestamp or exact root binding differs from the scanner receipt")
        export = BytesIO()
        manifest = native.export_generation(workspace.db, snapshot, export, hashlib.sha256(), bind_root=True)

    page = fixture.page(workspace, baseline, snapshot, {}, limit=30)["result"]
    seen = fixture.validate_rows(page, root, oracle, snapshot, 30)
    fixture.require(seen == oracle.keys() and manifest["rows"] == len(oracle)
                    and fixture.source_witness(root) == source,
                    "Native rows diverged from the independent source observation")
    _, records = export.getvalue().split(b"\n", 1)
    return manifest, records, dict(generation=generation, observed_utc_ms=observed, coverage=coverage)


def make(workspace, candidate, env, name, exported, previous=None, *, legacy=False, scope=None):
    manifest, records, observation = exported
    header = dict(manifest)
    if not legacy:
        header["observed_utc_ms"] = observation["observed_utc_ms"]
    if scope is not None:
        header["scope"] = scope
    destination = workspace.root / name
    data = json.dumps(header, ensure_ascii=False).encode("utf-8") + b"\n" + records
    refresh.make_snapshot(workspace, candidate, env, destination, data, previous=previous)
    with destination.open("rb") as stream:
        fixture.require(stream.read(8) == (b"RCFIDX03" if legacy else b"RCFIDX04"),
                        "Opt-in timestamp changed the wrong snapshot format")
    return destination


def pair(workspace, candidate, env, current, previous=None, *, refused=False):
    result = refresh.invoke(workspace, candidate, env, "pair", current, b"", previous=previous)
    if refused:
        fixture.require(result.returncode != 0 and not result.stdout,
                        "An invalid observation emitted a comparison frame")
        return result.stderr.decode("utf-8").strip()
    frame = result.stdout
    fixture.require(result.returncode == 0 and len(frame) >= 5 and frame[:1] == b"F"
                    and int.from_bytes(frame[1:5], "little") == len(frame) - 5,
                    f"Expected exactly one F frame: {result.stderr!r}")
    return json.loads(frame[5:])


def qualify(workspace, candidate, baseline):
    profile = workspace.root / "fidx-profile"
    workspace.mkdir(profile)
    env = native.isolated_environment(profile)
    source = workspace.source
    marker = source / "owned-marker.txt"
    workspace.write(marker, b"before")
    marker_id = workspace.files[marker]
    first = scan(workspace, baseline, source, 1, "complete")
    old = make(workspace, candidate, env, "old.rcidx", first)
    legacy = make(workspace, candidate, env, "legacy.rcidx", first, legacy=True)
    old_stamp = fixture.identity(old, False), fixture.sha256(old)
    fixture.require(fixture.identity(marker, False) == marker_id and marker.read_bytes() == b"before",
                    "The initial import changed the scanner source marker")

    workspace.overwrite(marker, b"changed outside the scanner")
    fixture.require(fixture.identity(marker, False) == marker_id, "Marker changed identity")
    second = scan(workspace, baseline, source, 2, "complete")
    current = make(workspace, candidate, env, "current.rcidx", second, previous=old)
    checks = workspace.report["checks"]
    expected = dict(scope=first[0]["scope"], root=str(source),
                    current=second[2], previous=first[2], comparison="complete", reason=None)
    samples = []
    observed_pairs = []
    for _ in range(3):
        started = time.perf_counter_ns()
        observed_pairs.append(pair(workspace, candidate, env, current, old))
        samples.append((time.perf_counter_ns() - started) / 1_000_000)
    checks["committed_pair"], checks["new_process_same_pair"] = observed_pairs[:2]
    fixture.require(all(observed == expected for observed in observed_pairs),
                    "The committed pair or its restart readback is incorrect")
    workspace.report["pair_readback"] = {
        "boundary": "Process invocation through collection of its single terminal frame and exit",
        "wall_ms": samples,
    }

    absent = workspace.root / "no-such-previous.rcidx"
    missing = dict(expected, previous=None, comparison="no_baseline", reason="missing_previous")
    checks["missing_previous"] = pair(workspace, candidate, env, current, absent)
    fixture.require(checks["missing_previous"] == missing
                    and pair(workspace, candidate, env, current) == missing,
                    "The no-baseline receipt misreported the current observation")

    legacy_obs = dict(first[2], observed_utc_ms=None)
    checks["legacy_previous"] = pair(workspace, candidate, env, current, legacy)
    fixture.require(checks["legacy_previous"] == dict(expected, previous=legacy_obs,
                    comparison="no_baseline", reason="unknown_observation_time"),
                    "A legacy snapshot acquired an invented observation time")

    fixture.require(workspace.junction(workspace.outside, source / "outside-junction"),
                    "The owned partial-coverage witness could not be created")
    third = scan(workspace, baseline, source, 3, "partial")
    incomplete = workspace.root / "interrupted.rcidx"
    header = dict(third[0], observed_utc_ms=third[2]["observed_utc_ms"])
    truncated = json.dumps(header, ensure_ascii=False).encode("utf-8") + b"\n"
    stopped = refresh.invoke(workspace, candidate, env, "refresh", incomplete, truncated, previous=current)
    fixture.require(stopped.returncode != 0 and not stopped.stdout and not incomplete.exists()
                    and b"import ended early" in stopped.stderr
                    and pair(workspace, candidate, env, current, old) == expected,
                    "An incomplete refresh changed the last committed pair")
    checks["interrupted_refresh_preserved_pair"] = True
    partial = make(workspace, candidate, env, "partial.rcidx", third, previous=current)
    checks["partial_coverage"] = pair(workspace, candidate, env, partial, current)
    fixture.require(checks["partial_coverage"] == dict(expected, current=third[2], previous=second[2],
                    comparison="limited_coverage"), "A partial observation was treated as complete")
    checks["skipped_generation"] = pair(workspace, candidate, env, partial, old)
    fixture.require(checks["skipped_generation"]["comparison"] == "no_baseline"
                    and checks["skipped_generation"]["reason"] == "incompatible_observations",
                    "Nonconsecutive observations were treated as a comparable pair")

    # Use a second observed NTFS root with a deliberately copied logical scope
    # number. The physical/root binding must protect against this collision.
    workspace.write(workspace.outside / "other-marker.txt", b"other observed root")
    alternate = scan(workspace, baseline, workspace.outside, 1, "complete")
    other = make(workspace, candidate, env, "other.rcidx", alternate, scope=expected["scope"])
    checks["wrong_root"] = pair(workspace, candidate, env, current, other)
    fixture.require(checks["wrong_root"]["comparison"] == "no_baseline"
                    and checks["wrong_root"]["reason"] == "incompatible_observations",
                    "A different physical root was treated as the same scope")

    # Keep path, logical scope, volume and sequential generations the same.
    # Only the actual NTFS directory identity is replaced.
    root_to_replace = workspace.outside / "root-to-replace"
    workspace.mkdir(root_to_replace)
    workspace.write(root_to_replace / "same-marker.txt", b"identical marker")
    previous_root_id = refresh.directory_identity(root_to_replace)
    same_path_prior = scan(workspace, baseline, root_to_replace, 1, "complete")
    prior_at_path = make(workspace, candidate, env, "previous-root.rcidx", same_path_prior)
    refresh.move_root(workspace, root_to_replace, workspace.outside / "retired-root")
    workspace.mkdir(root_to_replace)
    workspace.write(root_to_replace / "same-marker.txt", b"identical marker")
    current_root_id = refresh.directory_identity(root_to_replace)
    same_path_next = scan(workspace, baseline, root_to_replace, 2, "complete")
    fixture.require(previous_root_id[0] == current_root_id[0] and previous_root_id[1] != current_root_id[1]
                    and same_path_prior[0]["scope"] == same_path_next[0]["scope"]
                    and same_path_prior[0]["root"] == same_path_next[0]["root"],
                    "Expected the same scope and path with a different NTFS directory identity")
    current_at_path = make(workspace, candidate, env, "replaced-root.rcidx", same_path_next)
    checks["same_path_replaced_root"] = pair(workspace, candidate, env, current_at_path, prior_at_path)
    fixture.require(checks["same_path_replaced_root"] == dict(
        scope=same_path_next[0]["scope"], root=str(root_to_replace), current=same_path_next[2],
        previous=None, comparison="no_baseline", reason="incompatible_observations",
    ), "A replaced root at the same path was treated as a comparable pair")
    workspace.report["replaced_root_file_ids"] = [previous_root_id[1], current_root_id[1]]

    damaged = workspace.root / "altered-observation-time.rcidx"
    bytes_with_bad_time = bytearray(current.read_bytes())
    bytes_with_bad_time[68] ^= 1
    workspace.write(damaged, bytes_with_bad_time)
    checks["corrupted_current"] = pair(workspace, candidate, env, damaged, old, refused=True)
    checks["corrupted_previous"] = pair(workspace, candidate, env, current, damaged, refused=True)
    fixture.require(all("checksum" in checks[key].lower()
                        for key in ("corrupted_current", "corrupted_previous")),
                    "Time tampering did not reach full integrity validation")
    fixture.require(old_stamp == (fixture.identity(old, False), fixture.sha256(old))
                    and fixture.identity(marker, False) == marker_id
                    and marker.read_bytes() == b"changed outside the scanner",
                    "Pair readback altered the previous snapshot or the owned source marker")
    checks["old_snapshot_and_marker_preserved"] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("--sha256", required=True, help="Expected exact FIDX candidate digest")
    args = parser.parse_args()
    candidate, baseline = (path.resolve(strict=True) for path in (args.candidate, args.baseline))
    pinned = [(candidate, args.sha256.lower()), (baseline, native.BASELINE_SHA256)]
    fixture.require(os.name == "nt" and all(fixture.sha256(path) == digest for path, digest in pinned),
                    "Use the pinned Windows FIDX candidate and qualified v144 scanner")
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.fidx_observation_pair.v1",
                            candidate_sha256=pinned[0][1], baseline_sha256=pinned[1][1],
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
