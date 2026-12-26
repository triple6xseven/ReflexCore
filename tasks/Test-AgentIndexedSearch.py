"""Verify the Agent's indexed file search against owned NTFS sources."""

import argparse
from contextlib import closing
from datetime import date, datetime, time, timedelta
import os
from pathlib import Path
import runpy
import sqlite3
from types import SimpleNamespace


fixture = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FileIntelligence.py"))))


def selection(scope):
    return {
        "scope": scope["id"], "generation": scope["generation"], "root": scope["root"],
        "scanned_utc_ms": scope["scanned_utc_ms"],
    }


def request(scope, name, exact=True):
    return dict(selection(scope), name=name, exact=exact)


def local_day():
    day = date.today()
    return tuple(int(datetime.combine(boundary, time.min).timestamp() * 1000)
                 for boundary in (day, day + timedelta(days=1)))


def qualify_largest_log(workspace, exe):
    checks = workspace.report["checks"]
    start, end = local_day()
    logs = workspace.source / "logs"
    other = workspace.outside / "logs"
    partial = workspace.source / "partial"
    empty = workspace.source / "old-logs"
    for folder in (logs, other, partial, empty):
        workspace.mkdir(folder)

    def stamp(path, modified_ms):
        workspace.owned(path)
        prior = fixture.entry_stat(path)
        fixture.require((prior.st_dev, prior.st_ino) == workspace.files[path],
                        "A test timestamp update lost file identity")
        os.utime(fixture.long_path(path), ns=(prior.st_atime_ns, modified_ms * 1_000_000))
        observed = fixture.entry_stat(path)
        fixture.require((observed.st_dev, observed.st_ino) == workspace.files[path]
                        and observed.st_mtime_ns // 1_000_000 == modified_ms,
                        "Fixture timestamp or identity readback did not agree")
        return observed

    def log(path, length, modified_ms):
        workspace.write(path, b"x" * length)
        return stamp(path, modified_ms)

    def scan(folder):
        return fixture.invoke(workspace, exe, "scan", {"root": str(folder)})["result"]

    def rank(scope, **overrides):
        query = dict(selection(scope), day_start_utc_ms=start, next_day_utc_ms=end)
        return fixture.invoke(workspace, exe, "agent-largest-log", query | overrides)["result"]

    winner = logs / "startup.LOG"
    runner_up = logs / "worker.log"
    expected = log(winner, 240, start)
    log(runner_up, 91, start + 1)
    log(logs / "yesterday.log", 501, start - 1)
    log(logs / "next-day.log", 600, end)
    log(logs / "last-millisecond.log", 5, end - 1)
    log(logs / "today.txt", 700, start)
    workspace.mkdir(logs / "directory.log")
    log(other / "external.log", 800, start)
    log(empty / "historic.log", 1, start - 1)
    log(partial / "visible.log", 30, start)
    workspace.mkdir(partial / ".ssh")
    workspace.write(partial / ".ssh" / "fixture-only.log", b"Generated excluded data")
    scan(other)
    partial_scope = scan(partial)
    empty_scope = scan(empty)
    scope = scan(logs)

    before_sources = {root: fixture.source_witness(root) for root in (workspace.source, workspace.outside)}
    before_index = fixture.sha256(workspace.db)
    result = rank(scope)
    independently_ranked = sorted(
        (st.st_size, str(path)) for path, st in fixture.nodes(logs)
        if path.is_file() and path.suffix.casefold() == ".log"
        and start <= st.st_mtime_ns // 1_000_000 < end
    )
    fixture.require(result["state"] == "verified" and result["total"] == len(independently_ranked) == 3
                    and result["file"]["path"] == independently_ranked[-1][1] == str(winner)
                    and result["file"]["size_bytes"] == expected.st_size
                    and result["file"]["modified_utc_ms"] == expected.st_mtime_ns // 1_000_000
                    and result["file"]["file_id"] and result["file"]["volume_id"],
                    "The indexed maximum disagreed with the independent filesystem readback")
    fixture.require(result["scope"] == scope["id"] and result["generation"] == scope["generation"]
                    and result["day_start_utc_ms"] == start and result["next_day_utc_ms"] == end,
                    "The maximum is not bound to the selected scope, generation and day")
    checks["largest_log_verified_with_today_boundaries_and_scope"] = True
    missing = rank(empty_scope)
    partial_result = rank(partial_scope)
    fixture.require(missing["state"] == "none" and missing["total"] == 0 and missing["file"] is None,
                    "An empty rank returned a file")
    fixture.require(partial_scope["coverage"] == "partial" and partial_result["state"] == "partial"
                    and partial_result["total"] is None and partial_result["file"] is None,
                    "Partial coverage was treated as a verified maximum")
    checks["largest_log_partial_and_empty_return_no_file"] = True
    fixture.require(fixture.sha256(workspace.db) == before_index
                    and all(fixture.source_witness(root) == evidence for root, evidence in before_sources.items()),
                    "Read-only ranking changed the test index or source")
    checks["largest_log_preserved_source_and_index"] = True

    # The scanner stores an unknown size as NULL. Seed that legal observation
    # only in our generated index; normal ordering puts it behind both known logs.
    workspace.verify_root()
    fixture.require(fixture.entry_stat(workspace.db).st_nlink == 1, "The fixture index has an alias")
    def set_smallest_size(size):
        with closing(sqlite3.connect(workspace.db)) as db, db:
            fixture.require(db.execute("UPDATE entry SET size=? WHERE scope=? AND name=?",
                                       (size, scope["id"], "last-millisecond.log")).rowcount == 1,
                            "Could not set the fixture log size")
    set_smallest_size(None)
    try:
        unknown = rank(scope)
        fixture.require(unknown["state"] == "unconfirmed" and unknown["total"] == 3
                        and unknown["file"] is None,
                        "Two known sizes hid an unrankable third log")
    finally:
        set_smallest_size(5)
    checks["largest_log_requires_every_matching_size"] = True

    # Missing last-write time is legal even on a complete scan. Only logs
    # inside this scope affect membership; do not turn NULL into "another day".
    for selected, filename, original_modified in [
        (empty_scope, "historic.log", start - 1), (scope, "yesterday.log", start - 1)
    ]:
        def set_modified(value):
            with closing(sqlite3.connect(workspace.db)) as db, db:
                fixture.require(db.execute("UPDATE entry SET modified=? WHERE scope=? AND name=?",
                                           (value, selected["id"], filename)).rowcount == 1,
                                "Could not set the fixture log timestamp")
        set_modified(None)
        try:
            unknown = rank(selected)
            fixture.require(unknown["state"] == "unknown_dates" and unknown["total"] is None
                            and unknown["file"] is None,
                            "A log with unknown date was mistaken for a non-match")
            other_result = rank(scope if selected is empty_scope else empty_scope)
            fixture.require(other_result["state"] == ("verified" if selected is empty_scope else "none"),
                            "An undated log affected another scope")
        finally:
            set_modified(original_modified)
    checks["largest_log_requires_known_day_membership"] = True

    reveal = dict(selection(scope), **{key: result["file"][key] for key in ("id", "path", "file_id", "volume_id")})
    workspace.overwrite(winner, b"x" * 241)
    stamp(winner, start)
    result = rank(scope)
    fixture.require(result["state"] == "unconfirmed" and result["file"] is None,
                    "A changed winner inherited a verified result or fell through to the next log")
    fixture.invoke(workspace, exe, "agent-reveal", reveal, success=False)
    workspace.overwrite(winner, b"x" * 240)
    stamp(winner, start + 1)
    result = rank(scope)
    fixture.require(result["state"] == "unconfirmed" and result["file"] is None,
                    "An unchanged-size file with a changed timestamp was reported verified")
    fixture.invoke(workspace, exe, "agent-reveal", reveal, success=False)
    workspace.move(winner, logs / "original.bak")
    log(winner, 240, start)
    result = rank(scope)
    fixture.require(result["state"] == "unconfirmed" and result["file"] is None,
                    "A same-size, same-time replacement inherited the original identity")
    fixture.invoke(workspace, exe, "agent-reveal", reveal, success=False)
    checks["largest_log_size_timestamp_and_identity_rechecked"] = True

    log(logs / "same-size.log", 240, start + 10)
    latest = scan(logs)
    invalid = dict(selection(scope), day_start_utc_ms=start, next_day_utc_ms=end)
    fixture.invoke(workspace, exe, "agent-largest-log", invalid, success=False)
    fixture.invoke(workspace, exe, "agent-largest-log",
                   dict(selection(latest), day_start_utc_ms=start, next_day_utc_ms=start), success=False)
    result = rank(latest)
    fixture.require(result["state"] == "tie" and result["total"] == 4 and result["file"] is None,
                    "A tied maximum returned an arbitrary winner")
    checks["largest_log_tie_and_superseded_snapshot_refused"] = True

    workspace.verify_root()
    fixture.require(fixture.entry_stat(workspace.db).st_nlink == 1, "The fixture index has an alias")
    with closing(sqlite3.connect(workspace.db)) as db:
        with db:
            fixture.require(db.execute("UPDATE scope SET scanned_ms=? WHERE id=? AND generation=?",
                                       (start - 1, latest["id"], latest["generation"])).rowcount == 1,
                            "Could not seed an old observation in the owned test index")
    stale = rank(dict(latest, scanned_utc_ms=start - 1))
    fixture.require(stale["state"] == "stale" and stale["total"] is None and stale["file"] is None,
                    "A previous-day snapshot claimed a current-day result")
    checks["largest_log_previous_day_reported_stale"] = True


def qualify(workspace, exe):
    checks = workspace.report["checks"]
    empty = fixture.invoke(workspace, exe, "agent-scopes", {})["result"]
    fixture.require(empty == {"scopes": []} and not any(workspace.profile.iterdir()),
                    "Agent scope discovery created an index or returned an unbound folder")
    checks["empty_profile_no_index_created"] = True
    workspace.mkdir(workspace.source / "nested")
    target = workspace.source / "Plan Αlpha.md"
    duplicate = workspace.source / "nested" / target.name
    unrelated = workspace.outside / target.name
    for path in (target, duplicate, unrelated):
        workspace.write(path, b"Fixture data")
    workspace.write(workspace.source / "Recovery notes.txt", b"Generated notes")
    for index in range(6):
        workspace.write(workspace.source / f"report-{index}.txt", b"Report")
    fixture.invoke(workspace, exe, "scan", {"root": str(workspace.source)})
    fixture.invoke(workspace, exe, "scan", {"root": str(workspace.outside)})
    scopes = fixture.invoke(workspace, exe, "agent-scopes", {})["result"]["scopes"]
    scope = next(item for item in scopes if Path(item["root"]) == workspace.source)
    fixture.require(len(scopes) == 2, "Fixture scopes did not remain separate")
    before_sources = {root: fixture.source_witness(root) for root in (workspace.source, workspace.outside)}
    before_index = fixture.sha256(workspace.db)

    def search(name, *, exact=True):
        return fixture.invoke(workspace, exe, "agent-search", request(scope, name, exact))["result"]

    found = search(target.name.lower())
    paths = {Path(row["path"]) for row in found["verified"]}
    fixture.require(found["total"] == 2 and found["unconfirmed"] == 0 and paths == {target, duplicate},
                    "The Agent picked an ambiguous result or read a file in a different scope")
    verified = next(row for row in found["verified"] if Path(row["path"]) == target)
    reveal = selection(scope)
    reveal.update({key: verified[key] for key in ("id", "path", "file_id", "volume_id")})
    for bad in (dict(reveal, path=str(unrelated)), dict(reveal, volume_id="0000000000000000")):
        fixture.invoke(workspace, exe, "agent-reveal", bad, success=False)
    checks["explorer_refuses_wrong_path_and_volume"] = True
    checks["multiple_verified_candidates_and_scope_isolation"] = True
    contained = search("recovery", exact=False)
    fixture.require(contained["total"] == 1 and Path(contained["verified"][0]["path"]).name == "Recovery notes.txt",
                    "Deterministic substring search did not return the independent fixture file")
    broad = search("report", exact=False)
    fixture.require(broad["total"] == 6 and broad["verified"] == [] and broad["unconfirmed"] == 0,
                    "The Agent verified beyond its declared limit")
    miss = search("unknown.md")
    fixture.require(miss["total"] == 0 and not miss["verified"], "A missing result was reported as found")
    checks["substring_bounded_verification_and_no_match"] = True
    for bad in (dict(request(scope, target.name), root=str(workspace.outside)),
                dict(request(scope, target.name), scanned_utc_ms=0),
                request(scope, r"..\outside\Plan Αlpha.md")):
        fixture.invoke(workspace, exe, "agent-search", bad, success=False)
    checks["mismatched_scope_and_path_syntax_refused"] = True
    fixture.require(fixture.sha256(workspace.db) == before_index
                    and all(fixture.source_witness(root) == evidence for root, evidence in before_sources.items()),
                    "Read-only Agent operations changed an index or a source file")
    checks["source_and_database_preservation"] = True

    saved = workspace.source / "original.md"
    workspace.move(target, saved)
    workspace.write(target, b"Fixture data")
    changed = fixture.source_witness(workspace.source)
    found = search(target.name)
    fixture.require(found["total"] == 2 and found["unconfirmed"] == 1
                    and {Path(row["path"]) for row in found["verified"]} == {duplicate},
                    "A replacement with identical bytes inherited the indexed file's verified identity")
    fixture.require(fixture.source_witness(workspace.source) == changed, "Verification wrote to the replaced source")
    checks["same_name_same_bytes_replacement_refused"] = True
    fixture.invoke(workspace, exe, "agent-reveal", reveal, success=False)
    fixture.invoke(workspace, exe, "scan", {"root": str(workspace.source)})
    fixture.invoke(workspace, exe, "agent-search", request(scope, target.name), success=False)
    fixture.invoke(workspace, exe, "agent-reveal", reveal, success=False)
    checks["superseded_generation_refused"] = True
    checks["explorer_refuses_replaced_object_and_stale_generation"] = True

    cancelled = fixture.Worker(workspace, exe, "agent-search", None)
    cancelled.stop()
    result = cancelled.finish()
    fixture.require(result["exit"] != 0 and not result["result"], "Closed request produced an Agent observation")
    checks["owner_closed_before_request"] = True
    qualify_largest_log(workspace, exe)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runtime", type=Path)
    args = parser.parse_args()
    exe = args.runtime.resolve(strict=True)
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.agent_search_qualification.v1",
                            binary_sha256=fixture.sha256(exe),
                            harness_sha256=fixture.sha256(Path(__file__)))
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        qualify(workspace, exe)
        workspace.report["status"] = "passed"
    except BaseException as error:
        workspace.report.update(status="failed", failure=dict(type=type(error).__name__, message=str(error)))
        raise
    finally:
        workspace.persist()
        try:
            fixture.owned_worker_shutdown(workspace)
            workspace.cleanup()
        finally:
            workspace.persist()


if __name__ == "__main__":
    main()
