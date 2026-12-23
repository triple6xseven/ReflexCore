"""Verify bounded content search with an isolated Windows index and owned text files."""

import argparse
import hashlib
import json
from pathlib import Path
import runpy
from types import SimpleNamespace


fixture = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FileIntelligence.py"))))


def request(scope, terms):
    return {
        "query_id": 41, "scope": scope["id"], "generation": scope["generation"],
        "root": scope["root"], "scanned_utc_ms": scope["scanned_utc_ms"], "terms": terms,
    }


def qualify(workspace, exe):
    checks = workspace.report["checks"]
    source = workspace.source
    workspace.mkdir(source / "nested")
    target = source / "nested" / "notes.md"
    wide_query = "a" * 47 + "k"
    wide_word = "a" * 47 + "K"  # Same lowercase key, but 50 source bytes.
    text = f"Delta Заметка DELTA private-fixture-body {wide_word} {wide_word}s".encode("utf-8")
    workspace.write(target, text)
    workspace.write(source / "substring.txt", "deltaline Заметка".encode("utf-8"))
    workspace.write(source / "unsupported.json", text)
    workspace.write(source / "binary.txt", b"delta \xff")
    workspace.write(source / "oversize.txt", b"delta " * 12000)
    outside = workspace.outside / "outside.txt"
    workspace.write(outside, text)
    workspace.hardlink(outside, source / "alias.txt")
    scope = fixture.invoke(workspace, exe, "scan", {"root": str(source)})["result"]
    fixture.invoke(workspace, exe, "scan", {"root": str(workspace.outside)})
    before_sources = {root: fixture.source_witness(root) for root in (source, workspace.outside)}
    before_index = fixture.sha256(workspace.db)
    query = request(scope, ["delta", "ЗАМЕТКА"])

    def content(args=query):
        return fixture.invoke(workspace, exe, "content", args)

    lookup = content()
    result = lookup["result"]
    checks["content_sample"] = {key: result[key] for key in ("sampled", "verified", "truncated")}
    fixture.require(result["query_id"] == 41 and result["scope"] == scope["id"]
                    and result["generation"] == scope["generation"]
                    and result["sampled"] == 5 and result["verified"] == 2 and not result["truncated"],
                    "Content scope, encoding, size or alias accounting did not match the fixture")
    [hit] = result["matches"]
    fixture.require(Path(hit["entry"]["path"]) == target
                    and hit["evidence"]["sha256"] == hashlib.sha256(text).hexdigest()
                    and hit["evidence"]["terms"] == [{"term": "delta", "count": 2}, {"term": "заметка", "count": 1}]
                    and "private-fixture-body" not in json.dumps(result),
                    "Verified whole-word content evidence did not match the fixture")
    checks["unicode_whole_words_alias_size_encoding_and_scope"] = True
    [wide_hit] = content(dict(query, terms=[wide_query]))["result"]["matches"]
    fixture.require(Path(wide_hit["entry"]["path"]) == target
                    and wide_hit["evidence"]["terms"] == [{"term": wide_query, "count": 1}],
                    "A valid bounded keyword lost a wider equivalent whole word")
    checks["wider_source_spelling"] = True
    checks["native_lookup"] = {
        key: lookup[key] for key in ("elapsed_ms", "cpu_ms", "peak_working_set_bytes")
    }
    fixture.require(not content(dict(query, terms=["missing"]))["result"]["matches"],
                    "A nonexistent keyword produced a match")
    for bad in (dict(query, root=str(workspace.outside)), dict(query, scanned_utc_ms=0),
                dict(query, terms=[]), dict(query, terms=["delta", "DELTA"]),
                dict(query, terms=["delta?"])):
        fixture.invoke(workspace, exe, "content", bad, success=False)
    checks["no_match_scope_binding_and_keyword_refusals"] = True
    fixture.require(fixture.sha256(workspace.db) == before_index
                    and all(fixture.source_witness(root) == prior for root, prior in before_sources.items()),
                    "Content searches changed the database or source files")
    checks["read_only_preservation"] = True

    workspace.move(target, workspace.source / "original.md")
    workspace.write(target, text)
    replaced = content()["result"]
    fixture.require(replaced["verified"] == 1 and not replaced["matches"],
                    "A same-name replacement inherited the previous indexed file's content authority")
    checks["same_bytes_replacement_refused"] = True
    for i in range(18):
        workspace.write(source / f"sample-{i:02}.md", text)
    fresh = fixture.invoke(workspace, exe, "scan", {"root": str(source)})["result"]
    fixture.invoke(workspace, exe, "content", query, success=False)
    bounded = content(request(fresh, ["delta", "заметка"]))["result"]
    fixture.require(bounded["sampled"] == 16 and bounded["truncated"]
                    and 0 < len(bounded["matches"]) <= bounded["verified"] <= 16,
                    "The content query did not report its bounded coverage")
    checks["stale_generation_and_bounded_coverage"] = True

    worker = fixture.Worker(workspace, exe, "content", None)
    worker.stop()
    cancelled = worker.finish()
    fixture.require(cancelled["exit"] != 0 and not cancelled["result"],
                    "Closed request produced content results")
    checks["owner_closed_before_request"] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runtime", type=Path)
    exe = parser.parse_args().runtime.resolve(strict=True)
    workspace = fixture.Workspace()
    workspace.report.update(schema="reflexcore.file_intelligence.content_qualification.v1",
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
