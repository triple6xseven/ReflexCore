"""Paired native count benchmark on the isolated one-million-row metadata fixture."""
import argparse
from contextlib import closing
import json
from pathlib import Path
import runpy
import sqlite3
from types import SimpleNamespace

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("candidate", type=Path)
parser.add_argument("baseline", type=Path)
parser.add_argument("--rows", type=int, choices=(100_000, 1_000_000), default=1_000_000)
parser.add_argument("--samples", type=int, choices=(11, 21), default=21)
args = parser.parse_args()
runner = Path(__file__).with_name("Test-FileIntelligence-SearchSession.py")
harness = SimpleNamespace(**runpy.run_path(str(runner)))
fixture = harness.fixture
preview = harness.preview
new = args.candidate.resolve(strict=True)
old = args.baseline.resolve(strict=True)
workspace = fixture.Workspace()
workspace.report.update(
    schema="reflexcore.file_intelligence.count_plan_benchmark.v1",
    candidate_sha256=fixture.sha256(new), baseline_sha256=fixture.sha256(old),
    harness_sha256=fixture.sha256(Path(__file__)), matches={},
)
workspace.persist()
print(f"Qualification receipt: {workspace.report_path}", flush=True)

try:
    before = fixture.source_witness(workspace.source)
    initialized = fixture.invoke(workspace, old, "scan", {"root": str(workspace.source)})
    fixture.require(initialized["exit"] == 0, "Previous native runtime did not create an isolated store")
    scope, setup = preview.seed_metadata(workspace, old, args.rows)
    witness_id = scope["id"]
    with closing(sqlite3.connect(workspace.db)) as db:
        with db:
            parent = db.execute(
                "INSERT INTO directory(scope,relative,path_key) VALUES (?,?,?)",
                (witness_id, "Δ-Abgleich", "OWNED\\Δ-ABGLEICH"),
            ).lastrowid
            db.executemany(
                "INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,created,modified,attributes)"
                " VALUES (?,?,?,?,?,0,?,?,?,32)",
                [(witness_id, parent, value, "RÉSUMÉ-Ω.PDF", "PDF", 145, 1_700_000_000_000, 1_700_000_000_000)
                 for value in ("Résumé-Ω.pdf", "résumé-Ω.PDF")],
            )
            db.execute("UPDATE scope SET files=files+2,dirs=dirs+1 WHERE id=?", (witness_id,))
    workspace.report["database"] = setup
    workspace.persist()
    narrow = {"extension": "pdf", "path": "group-000", "min_bytes": 16,
              "created_after_ms": 1_700_000_000_000, "sort": "size", "descending": True}
    cases = (
        ("narrow", narrow, True),
        ("broad", dict(narrow, path=f"synthetic-{args.rows}"), True),
        ("broad_rare_size", dict(narrow, path=f"synthetic-{args.rows}", min_bytes=17, max_bytes=17), True),
        ("narrow_rare_size", dict(narrow, min_bytes=17, max_bytes=17), True),
        ("unicode_ties", dict(narrow, path="δ-abgleich", sort="name", descending=False), True),
        ("absent_path", dict(narrow, path="not-an-indexed-directory"), True),
        ("exact_name_fallback", dict(narrow, name=preview.synthetic_name(0), exact=True), False),
        ("no_path_fallback", {"name": "no-indexed-item-has-this-text", "min_bytes": 16}, False),
        ("only_max_size", {key: value for key, value in dict(narrow, max_bytes=1024).items() if key != "min_bytes"}, False),
        ("unicode_late_page", dict(narrow, path="δ-abgleich", sort="name", descending=True, offset=1, limit=1), False),
    )
    for ordinal, (label, query, measured) in enumerate(cases):
        prepared = {"scope": witness_id, "generation": scope["generation"], "limit": 30, **query}
        expected = fixture.invoke(workspace, old, "search", prepared)["result"]
        legacy = fixture.invoke(workspace, new, "search", prepared)["result"]
        for field in ("scope", "generation", "rows", "total"):
            fixture.require(expected[field] == legacy[field], f"One-shot {label} {field} changed")
        if label == "unicode_ties":
            fixture.require(expected["total"] == 2 and
                            [row["name"] for row in expected["rows"]] == ["Résumé-Ω.pdf", "résumé-Ω.PDF"],
                            "Independent Unicode stable tie witness failed")
        if label == "absent_path":
            fixture.require(expected["total"] == 0 and not expected["rows"], "Absent path is not a zero witness")
        stats = {"baseline": [], "candidate": []}
        with harness.SearchSession(workspace, old) as previous, harness.SearchSession(workspace, new) as current:
            turns = args.samples + 1 if measured else 2
            for index in range(turns):
                modes = (("baseline", previous), ("candidate", current))
                request = {"query_id": 100 * (ordinal + 1) + index, "query": prepared}
                for name, session in modes[::1 if index % 2 == 0 else -1]:
                    sample = harness.measure_session(session, request, expected)
                    if index:
                        stats[name].append(sample)
            fixture.require(previous.child.poll() is None and current.child.poll() is None,
                            "Warm benchmark lost a native worker")
        workspace.report["matches"][label] = {
            "total": expected["total"], "ordered_rows": len(expected["rows"]),
            **{name: {"samples": values, "statistics":
                {field: preview.distribution([item[field] for item in values]) for field in values[0]}}
               for name, values in stats.items()},
        }
        workspace.persist()
    fixture.require(fixture.source_witness(workspace.source) == before, "Generated source changed")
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
        workspace.report["cleanup"] = {"removed": False, "reason": str(error), "retained": str(workspace.root)}
        raise
    finally:
        workspace.persist()
print(f"Verified {len(workspace.report['matches'])} count-plan cases.", flush=True)
