"""Verify native scope removal and refresh on an owned Windows database."""

import argparse
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import runpy
import sqlite3
import time
from types import SimpleNamespace


PREVIEW = Path(__file__).with_name("Test-FileIntelligence-Preview.py")
preview = SimpleNamespace(**runpy.run_path(str(PREVIEW)))
fixture = preview.fixture
TARGET, RETAINED = 1, 2
LEGACY = ("scope", "parent", "extension")
LEGACY_SORT = (("scope", "name_key", "id"), ("scope", "size", "id"))
COMPACT_SORT = (("scope", "name_key"), ("scope", "size"))


def parent_keys(db):
    return tuple(row[0] for row in db.execute(
        "SELECT name FROM pragma_index_info('entry_parent_extension') ORDER BY seqno"))


def digest(db, scope):
    result = hashlib.sha256()
    for table in ("scope", "directory", "entry", "monitor_preference"):
        key = "id" if table == "scope" else "scope"
        order = "scope" if table == "monitor_preference" else "id"
        result.update(table.encode())
        for row in db.execute(f"SELECT * FROM {table} WHERE {key}=? ORDER BY {order}", (scope,)):
            result.update(json.dumps(row, ensure_ascii=True, separators=(",", ":")).encode())
            result.update(b"\n")
    return result.hexdigest()


def query_plan(db):
    db.execute("PRAGMA foreign_keys=ON")
    return [row[3] for row in db.execute("EXPLAIN QUERY PLAN DELETE FROM directory WHERE id=1")]


def sizes(path):
    sizes_by_file = {file.name: file.stat().st_size for file in path.parent.glob("index.sqlite3*")}
    return {"store_files": sizes_by_file, "logical_bytes": sum(sizes_by_file.values()),
            "database_allocated_bytes": fixture.allocation_bytes(path)}


def has_parent_seek(db):
    keys = tuple(row[0] for row in db.execute(
        "SELECT name FROM pragma_index_info('entry_directory_parent') ORDER BY seqno"))
    fixture.require(keys in ((), ("parent",)), "Unexpected maintenance index definition")
    return bool(keys)


def sorting_keys(db):
    return tuple(tuple(row[0] for row in db.execute(
        f"SELECT name FROM pragma_index_info('{index}') ORDER BY seqno"))
                 for index in ("entry_name", "entry_size"))


def configure_indexes(db, *, legacy):
    for index, key in (("entry_name", "name_key"), ("entry_size", "size DESC")):
        db.execute(f"DROP INDEX {index}")
        suffix = ",id" if legacy else ""
        db.execute(f"CREATE INDEX {index} ON entry(scope,{key}{suffix})")
    if legacy:
        db.execute("DROP INDEX IF EXISTS entry_directory_parent")
    else:
        db.execute("CREATE INDEX IF NOT EXISTS entry_directory_parent ON entry(parent)")


def seed_dense(real_store, workspace, rows):
    """Populate only synthetic metadata using a copy of the real native schema."""
    with closing(sqlite3.connect(workspace.db)) as db:
        db.backup(real_store)
    real_store.execute("PRAGMA foreign_keys=ON")
    real_store.execute("BEGIN")
    for scope in (TARGET, RETAINED):
        parents = []
        root = real_store.execute("SELECT root FROM scope WHERE id=?", (scope,)).fetchone()[0]
        for group in range(192):
            relative = f"synthetic-group-{group:03d}"
            parents.append(real_store.execute(
                "INSERT INTO directory(scope,relative,path_key) VALUES (?,?,?)",
                (scope, relative, (root + "\\" + relative).upper()),
            ).lastrowid)
        real_store.executemany(
            """INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,
                                 created,modified,attributes)
               VALUES(?,?,?,?,?,0,?,?,?,32)""",
            ((scope, parents[i % 192], preview.synthetic_name(i), preview.synthetic_name(i).upper(),
              preview.synthetic_extension(i).upper(), 16 + i % 997,
              1_700_000_000_000 + i % 89, 1_700_000_000_000 + i % 89) for i in range(rows)),
        )
        real_store.execute(
            "UPDATE scope SET files=files+?1,dirs=dirs+192,logical=(SELECT sum(size) FROM entry WHERE scope=?2)"
            " WHERE id=?2", (rows, scope),
        )
    configure_indexes(real_store, legacy=True)
    real_store.commit()


def restore(workspace, saved):
    workspace.verify_root()
    fixture.require(not workspace.active_workers and fixture.entry_stat(workspace.db).st_nlink == 1,
                    "The private store is held by another operation")
    with closing(sqlite3.connect(workspace.db, isolation_level=None)) as db:
        saved.backup(db)
        fixture.require(db.execute("PRAGMA journal_mode=WAL").fetchone()[0] == "wal",
                        "Native fixture requires WAL")
        fixture.require(db.execute("PRAGMA wal_checkpoint(TRUNCATE)").fetchone()[0] == 0,
                        "Fixture WAL did not reset before the operation")


def verify_committed(workspace, exe, expected, *, legacy_keys, deadline=25):
    before = sizes(workspace.db)
    with closing(sqlite3.connect(workspace.db, isolation_level=None)) as reader:
        reader.execute("BEGIN")
        before_plan = query_plan(reader)
        old_scope = reader.execute(
            "SELECT generation,files FROM scope WHERE id=?", (TARGET,)).fetchone()
        worker = fixture.Worker(workspace, exe, "remove", {"scope": TARGET})
        worker.stop()  # A standalone pipe may close immediately after its JSON request.
        run = worker.finish(timeout=deadline)
        fixture.require(run["exit"] == 0 and run["result"] == {"removed": True},
                        f"Native scope removal failed: {run['stderr']}")
        with closing(sqlite3.connect(workspace.db)) as witness:
            after_plan = query_plan(witness)
            fixture.require(parent_keys(witness) == LEGACY and has_parent_seek(witness) == (not legacy_keys) and
                            sorting_keys(witness) == (LEGACY_SORT if legacy_keys else COMPACT_SORT),
                            "Committed index has unexpected keys")
            fixture.require(all(witness.execute(
                f"SELECT count(*) FROM {table} WHERE {key}=?",
                (TARGET,)).fetchone() == (0,) for table, key in
                (("scope", "id"), ("entry", "scope"), ("directory", "scope"),
                 ("monitor_preference", "scope"))), "Target metadata was not fully removed")
            fixture.require(digest(witness, RETAINED) == expected
                            and not witness.execute("PRAGMA foreign_key_check").fetchall(),
                            "Removal changed unrelated metadata or foreign keys")
        fixture.require(reader.execute(
            "SELECT generation,files FROM scope WHERE id=?", (TARGET,)).fetchone() == old_scope,
            "The existing reader lost its committed snapshot")
        during_reader = sizes(workspace.db)
        reader.rollback()
    return {"native_ms": run["elapsed_ms"], "native_cpu_ms": run["cpu_ms"],
            "native_peak_working_set_bytes": run["peak_working_set_bytes"],
            "pinned_prior_snapshot": old_scope, "plan_before": before_plan, "plan_after": after_plan,
            "before": before, "with_reader_after_commit": during_reader,
            "after_reader_closed": sizes(workspace.db)}


def qualify(workspace, baseline, candidate, rows):
    checks = workspace.report["checks"]
    for directory, name in ((workspace.source, "RésumÉ.txt"), (workspace.outside, "unrelated.txt")):
        workspace.write(directory / name, name.encode("utf-8"))
    fixtures = {directory: fixture.source_witness(directory)
                for directory in (workspace.source, workspace.outside)}
    for directory in fixtures:
        fixture.invoke(workspace, baseline, "scan", {"root": str(directory)})
    fixture.invoke(workspace, candidate, "monitor", {"scope": RETAINED, "mode": "paused"})

    with closing(sqlite3.connect(":memory:")) as saved:
        seed_at = time.perf_counter()
        seed_dense(saved, workspace, rows)
        checks["seed_ms"] = (time.perf_counter() - seed_at) * 1000
        checks["rows_per_scope"] = rows
        expected = {scope: digest(saved, scope) for scope in (TARGET, RETAINED)}

        restore(workspace, saved)
        missing = fixture.invoke(workspace, candidate, "remove", {"scope": 999_999})
        fixture.require(missing["result"] == {"removed": False}, "Missing scope was accepted")
        with closing(sqlite3.connect(workspace.db)) as witness:
            fixture.require(parent_keys(witness) == LEGACY and not has_parent_seek(witness) and
                            sorting_keys(witness) == LEGACY_SORT,
                            "A request without a target changed the index")
        checks["missing_scope_kept_legacy_index"] = True

        # A separate writer prevents the native worker from acquiring write
        # authority until the caller has already closed its owning input.
        with closing(sqlite3.connect(workspace.db, isolation_level=None)) as lock:
            lock.execute("BEGIN IMMEDIATE")
            worker = fixture.Worker(workspace, candidate, "remove",
                                    {"scope": TARGET, "cancel_on_disconnect": True})
            worker.stop()
            lock.rollback()
        cancelled = worker.finish(timeout=10)
        fixture.require(cancelled["result"] is None and cancelled["exit"] != 0
                        and any("Index scope removal cancelled" in line for line in cancelled["stderr"]),
                        f"The opted-in child did not observe owner EOF: {cancelled['stderr']}")
        with closing(sqlite3.connect(workspace.db)) as witness:
            fixture.require(parent_keys(witness) == LEGACY and not has_parent_seek(witness) and
                            sorting_keys(witness) == LEGACY_SORT and
                            {scope: digest(witness, scope) for scope in expected} == expected,
                            "Cancelled removal changed either scope or the index definition")
        checks["cancelled_before_commit"] = {"owner_eof": True, "native_ms": cancelled["elapsed_ms"]}
        workspace.persist()

        checks["legacy_index_migration_and_native_remove"] = verify_committed(
            workspace, candidate, expected[RETAINED], legacy_keys=False)
        retained_query = {"scope": RETAINED, "extension": "json",
                          "path": "synthetic-group-002", "sort": "size", "descending": True}
        old = fixture.invoke(workspace, baseline, "search", retained_query)["result"]
        fresh = fixture.invoke(workspace, candidate, "search", retained_query)["result"]
        fixture.require(old["total"] > 0 and all(old[key] == fresh[key]
                        for key in ("scope", "generation", "rows", "total")),
                        "The previous runtime disagrees with the migrated index")
        checks["rollback_binary_readback"] = {"exact_total": old["total"], "generation": old["generation"]}
        workspace.persist()

        if baseline != candidate:
            restore(workspace, saved)
            checks["prior_native_remove"] = verify_committed(
                workspace, baseline, expected[RETAINED], legacy_keys=True)

        # The same two scopes with a pre-existing maintenance index.
        with saved:
            configure_indexes(saved, legacy=False)
        restore(workspace, saved)
        checks["native_remove_after_migration"] = verify_committed(
            workspace, candidate, expected[RETAINED], legacy_keys=False)

        # Refresh regenerates the first scope from only the real owned files.
        with saved:
            configure_indexes(saved, legacy=True)
        restore(workspace, saved)
        native = fixture.invoke(workspace, candidate, "scan", {"root": str(workspace.source)})
        with closing(sqlite3.connect(workspace.db)) as witness:
            fixture.require(parent_keys(witness) == LEGACY and has_parent_seek(witness)
                            and sorting_keys(witness) == COMPACT_SORT
                            and digest(witness, RETAINED) == expected[RETAINED]
                            and not witness.execute("PRAGMA foreign_key_check").fetchall(),
                            "Existing-scope refresh changed another scope or left the old index")
        fixture.require(native["result"]["id"] == TARGET and native["result"]["files"] == 1
                        and native["result"]["generation"] == 2,
                        "Refresh failed to publish the real fixture snapshot")
        checks["refresh_existing_scope"] = {"native_ms": native["elapsed_ms"], "generation": 2}

    fixture.require(all(fixture.source_witness(directory) == witness
                        for directory, witness in fixtures.items()), "Indexed sources were changed")
    checks["source_preservation"] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--baseline", type=Path, help="Verified previous native executable")
    parser.add_argument("--rows", type=int, choices=(8192, 100000), default=8192)
    args = parser.parse_args()
    fixture.require(os.name == "nt", "Scope removal qualification requires Windows")
    candidate = args.candidate.resolve(strict=True)
    baseline = args.baseline.resolve(strict=True) if args.baseline else candidate
    for exe in (candidate, baseline):
        fixture.require(exe.name.casefold() == "reflexcore.exe", "Unexpected executable")
    workspace = fixture.Workspace()
    workspace.report.update({
        "schema": "reflexcore.file_intelligence.scope_maintenance_qualification.v1",
        "binary_sha256": fixture.sha256(candidate), "baseline_sha256": fixture.sha256(baseline),
        "harness_sha256": fixture.sha256(Path(__file__)),
        "boundary": "Native process timings for bounded generated metadata, independent database "
                    "readback, and actual refresh of an owned source fixture.",
    })
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        qualify(workspace, baseline, candidate, args.rows)
        workspace.report["status"] = "passed"
    except BaseException as error:
        workspace.report["status"] = "failed"
        workspace.report["failure"] = {"type": type(error).__name__, "message": str(error)}
        raise
    finally:
        workspace.persist()
        try:
            fixture.owned_worker_shutdown(workspace)
            workspace.cleanup()
        except BaseException as error:
            workspace.report["cleanup"] = {"removed": False, "reason": str(error),
                                            "retained": str(workspace.root)}
            raise
        finally:
            workspace.persist()
    print(f"Verified {len(workspace.report['checks'])} scope-maintenance checks.", flush=True)


if __name__ == "__main__":
    main()
