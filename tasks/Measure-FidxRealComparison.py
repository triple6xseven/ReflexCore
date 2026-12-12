"""Compare FIDX and SQLite on one owned Windows NTFS tree of public project files."""

import argparse
from contextlib import ExitStack
import json
import os
from pathlib import Path
import runpy
import stat
import subprocess
import time
from types import SimpleNamespace


real = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Measure-FidxRealNtfs.py"))))
fixture, active, native, direct = real.fixture, real.active, real.native, real.direct
wire = native.harness

CASES = {
    "exact": {"name": "Cargo.toml", "exact": True},
    "common": {"name": "mod"},
    "rare": {"name": "FileIntelligenceWorkspace"},
    "missing": {"name": "reflex-witness-absent-a26b9df0"},
    "ranked": {"kind": "file", "extension": "rs", "sort": "size", "descending": True},
}


def extend(workspace, copies):
    # Everything below source has already been materialized from pinned public inputs.
    paths = [(path, stat.S_ISDIR(info.st_mode)) for path, info in fixture.nodes(workspace.source)]
    for index in range(1, copies):
        folder = workspace.source / f"corpus-{index:02}"
        workspace.mkdir(folder)
        for path, directory in paths:
            target = folder / path.relative_to(workspace.source)
            if directory:
                workspace.mkdir(target)
            else:
                workspace.write(target, Path(fixture.long_path(path)).read_bytes())


def independently_matching(name, entry, case):
    path = Path(name)
    query = case.get("name", "").lower()
    matches_name = path.name.lower() == query if case.get("exact") else query in path.name.lower()
    return (matches_name and (not case.get("kind") or not entry["directory"])
            and (not case.get("extension") or path.suffix.lower() == "." + case["extension"]))


def search(session, scope, index, options, expected, root, oracle, *, cold=False):
    request = wire.query(scope, index, limit=50, offset=0, **options)
    before = native.counters(session.child)
    started = session.started if cold else time.perf_counter()
    session.request(request)
    first, final, page_ms, terminal_ms = wire.body_pair(session, started)
    counters = native.counters(session.child)
    rows = final["rows"]
    fixture.require(first.get("total") is None and final["total"] == expected
                    and first["rows"] == rows and len(rows) == min(50, expected),
                    "A search page or exact count disagrees with independent NTFS enumeration")
    seen = set()
    for page in (first, final):
        fixture.require((page["scope"], page["generation"], page["query_id"], page["offset"], page["limit"])
                        == (scope["id"], scope["generation"], index, 0, 50),
                        "Search response identity changed")
    for row in rows:
        path = fixture.normalize_path(row["path"], root)
        fixture.require(path not in seen and path in oracle
                        and independently_matching(path, oracle[path], options),
                        "Search returned a duplicate or unexpected path")
        seen.add(path)
        fixture.require(row["name"] == Path(path).name
                        and (row["kind"] == "directory") == oracle[path]["directory"]
                        and (oracle[path]["directory"] or row["size_bytes"] == oracle[path]["bytes"]),
                        "Returned metadata disagrees with independent NTFS enumeration")
    counters.update(first_page_ms=page_ms, terminal_ms=terminal_ms,
                    request_cpu_ms=counters["cpu_ms"] - before["cpu_ms"],
                    request_page_faults=counters["page_faults"] - before["page_faults"])
    return counters, [direct.page_without_local_id(row) for row in rows]


def compare_pair(workspace, scope_by_arm, sessions, index, case_name, options, expected, oracle, cold):
    measurements = {}
    pages = {}
    arms = tuple(sessions)
    for arm in (arms if index % 2 == 0 else arms[::-1]):
        measurements[arm], pages[arm] = search(sessions[arm], scope_by_arm[arm], index, options,
                                               expected, workspace.source, oracle, cold=cold)
    if pages["sqlite"] != pages["fidx"]:
        workspace.report["first_parity_failure"] = {"case": case_name, "trial": index,
                                                    "sqlite": pages["sqlite"][:3], "fidx": pages["fidx"][:3]}
        raise RuntimeError(f"Ordered paths or metadata differ for {case_name}")
    return measurements


def steady_samples(workspace, factories, scopes, case_name, options, expected, oracle, samples):
    # Each arm is measured for the same scope that arm originally committed.
    # Rotate first use without starting the other arm before a cold sample.
    with ExitStack() as stack:
        sessions = {key: stack.enter_context(factory()) for key, factory in factories.items()}
        compare_pair(workspace, scopes, sessions, 1, case_name, options, expected, oracle, False)
        return [compare_pair(workspace, scopes, sessions, index, case_name, options, expected, oracle, False)
                for index in range(2, samples + 2)]


def cold_samples(workspace, factories, scopes, options, expected, oracle, samples):
    measured = []
    arms = tuple(factories)
    for index in range(1, samples + 1):
        times = {}
        pages = {}
        for arm in (arms if index % 2 == 0 else arms[::-1]):
            with factories[arm]() as session:
                times[arm], pages[arm] = search(session, scopes[arm], index, options, expected,
                                                workspace.source, oracle, cold=True)
        fixture.require(pages["sqlite"] == pages["fidx"], "Cold process exact-name results changed")
        measured.append(times)
    return measured


def qualify(workspace, args, oracle, excluded):
    store = workspace.root / "fidx"
    snapshot = active.generation_path(store, 1)
    root_id = direct.refresh.directory_identity(workspace.source)[1]
    active.initialize(workspace, args.fidx, workspace.source, store)
    result, scan = real.measure(workspace, args.fidx, store, "advance", 0)
    snapshot_storage = real.verify_snapshot(snapshot, result, workspace.source, root_id, oracle, excluded, False)
    first = fixture.invoke(workspace, args.sqlite, "scan", {"root": str(workspace.source)})
    reference = first["result"]
    fixture.require((reference["files"], reference["dirs"], reference["coverage"], reference["skipped"])
                    == (result["files"], result["dirs"], result["coverage"], result["skipped"]),
                    "The writers disagree on the committed coverage")
    workspace.report["builds"] = {
        "sqlite": {key: value for key, value in first.items() if key not in {"stderr", "progress"}},
        "fidx": {"result": result, "metrics": scan},
    }
    workspace.report["storage"] = {
        "sqlite": native.file_sizes(native.sqlite_files(workspace.db)),
        "fidx": snapshot_storage,
    }
    scopes = {"sqlite": reference, "fidx": {"id": result["scope"], "generation": result["generation"]}}
    factories = {
        "sqlite": lambda: wire.SearchSession(workspace, args.sqlite),
        "fidx": lambda: native.SnapshotSession(workspace, args.fidx, snapshot, workspace.profile),
    }
    workspace.report["search"] = {}
    for case_name, options in CASES.items():
        expected = sum(independently_matching(path, info, options) for path, info in oracle.items())
        fixture.require((expected > 0) != (case_name == "missing"),
                        "The benchmark corpus did not exercise the requested search case")
        warm = steady_samples(workspace, factories, scopes, case_name, options, expected, oracle, args.samples)
        workspace.report["search"][case_name] = {"expected_total": expected, "warm": warm}
        if case_name == "exact":
            workspace.report["search"][case_name]["cold"] = cold_samples(
                workspace, factories, scopes, options, expected, oracle, args.samples)
        workspace.persist()
    return snapshot, result


def qualify_studio(workspace, args, snapshot, result):
    expected = workspace.source / "ui" / "FileIntelligenceWorkspace.cs"
    fixture.require(expected.is_file(), "The frozen project lacks the known Studio search target")
    scope = {
        "id": result["scope"], "generation": result["generation"], "root": result["root"],
        "files": result["files"], "dirs": result["dirs"], "skipped": result["skipped"],
        "coverage": result["coverage"], "scanned_utc_ms": result["observed_utc_ms"],
        "logical_bytes": result["logical_bytes"], "monitoring": "disabled",
    }
    receipt = workspace.profile / "studio-scopes.json"
    workspace.write(receipt, json.dumps({"scopes": [scope], "cache": "snapshot",
                                         "index_bytes": snapshot.stat().st_size}).encode("utf-8"))
    environment = native.isolated_environment(workspace.profile)
    environment["REFLEXCORE_COMPANION_DIRECTORY"] = str(workspace.outside)
    environment["DOTNET_CLI_TELEMETRY_OPTOUT"] = "1"
    environment["DOTNET_NOLOGO"] = "1"
    powershell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    assembly = workspace.profile / "FidxStudioFixture.dll"
    fixture.require(not assembly.exists(), "The fixture assembly path is already occupied")
    try:
        worker = subprocess.run(
            [str(powershell), "-STA", "-NoProfile", "-NonInteractive", "-File",
             str(Path(__file__).resolve().with_name("Test-FidxStudio.ps1")), "-Studio", str(args.studio),
             "-Fidx", str(args.fidx), "-Snapshot", str(snapshot), "-ScopeReceipt", str(receipt),
             "-ExpectedPath", str(expected)], cwd=workspace.profile, env=environment,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=60, encoding="utf-8", errors="replace")
        workspace.report["studio"] = {"exit": worker.returncode, "stdout": worker.stdout.strip(),
                                      "stderr": worker.stderr.strip(), "studio_sha256": args.studio_sha256}
        fixture.require(worker.returncode == 0, "The isolated Studio witness failed")
        witness = json.loads(worker.stdout)
        fixture.require(witness.get("provisional_row_realized") and witness.get("exact_count_confirmed")
                        and witness.get("no_match_confirmed"), "The Studio test did not verify all search phases")
    finally:
        if assembly.exists():
            workspace.files[assembly] = fixture.identity(assembly, False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("sqlite", "fidx"):
        parser.add_argument(f"--{name}", type=Path, required=True)
        parser.add_argument(f"--{name}-sha256", required=True)
    parser.add_argument("--repository", type=Path, required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--profile", choices=("project", "project-deps"), default="project-deps")
    parser.add_argument("--crate-cache", type=Path)
    parser.add_argument("--copies", type=int, default=1, choices=range(1, 5))
    parser.add_argument("--samples", type=int, default=12, choices=range(2, 22))
    parser.add_argument("--studio", type=Path)
    parser.add_argument("--studio-sha256")
    args = parser.parse_args()
    if args.studio:
        args.studio = args.studio.resolve(strict=True)
        fixture.require(args.copies == 1 and args.studio_sha256 and
                        fixture.sha256(args.studio) == args.studio_sha256.lower(),
                        "Use a pinned Studio assembly and one copy for the unique UI query")
    binaries = {name: getattr(args, name).resolve(strict=True) for name in ("sqlite", "fidx")}
    hashes = {name: getattr(args, f"{name}_sha256").lower() for name in binaries}
    for name, binary in binaries.items():
        fixture.require(fixture.sha256(binary) == hashes[name], f"Unverified executable: {name}")
        setattr(args, name, binary)
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.fidx_real_comparison.v1",
                            binaries_sha256=hashes, harness_sha256=fixture.sha256(Path(__file__)))
    workspace.persist()
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    try:
        provenance = real.corpus.stage(workspace, args.repository, args.revision, args.crate_cache, args.profile)
        extend(workspace, args.copies)
        before, oracle, counts = real.independent_source(workspace)
        excluded = [prefix + path for path in real.EXCLUDED_VENDOR_ROOTS
                    for prefix in [""] + [f"corpus-{i:02}/" for i in range(1, args.copies)]
                    if prefix + path in oracle]
        oracle = {path: info for path, info in oracle.items()
                  if not any(path == parent or path.startswith(parent + "/") for parent in excluded)}
        workspace.report.update(corpus=provenance, copies=args.copies, materialized=counts,
                                excluded=excluded, indexed_entries=len(oracle),
                                cache="Warmed filesystem; warm repeated queries and fresh-process exact lookup")
        workspace.persist()
        snapshot, result = qualify(workspace, args, oracle, excluded)
        if args.studio:
            qualify_studio(workspace, args, snapshot, result)
        fixture.require(fixture.source_witness(workspace.source) == before,
                        "The fixture source changed during observation")
        workspace.report.update(status="passed", source_unchanged=True)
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
