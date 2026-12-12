"""Verify the Agent's indexed file search against owned NTFS sources."""

import argparse
from pathlib import Path
import runpy
from types import SimpleNamespace


fixture = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FileIntelligence.py"))))


def request(scope, name, exact=True):
    return {
        "scope": scope["id"], "generation": scope["generation"], "root": scope["root"],
        "scanned_utc_ms": scope["scanned_utc_ms"], "name": name, "exact": exact,
    }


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
    reveal = {key: request(scope, target.name)[key]
              for key in ("scope", "generation", "root", "scanned_utc_ms")}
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
