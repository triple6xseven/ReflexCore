"""Independent fixed EN/RU query panel against an owned committed catalogue."""
import json
from pathlib import Path
import subprocess
import sys


def evaluate(exe: Path, cwd: Path, panel_file: Path, report_only: bool = False) -> dict:
    panel = json.loads(panel_file.read_text(encoding="utf-8"))
    legacy_panel = panel_file.name == "KnowledgeSearchEvaluation.json"
    if legacy_panel:
        assert len(panel) == 58
    else:
        assert 32 <= len(panel) <= 100
    directory = json.loads(subprocess.check_output(["git", "show", "HEAD:docs/engineering-knowledge.json"], cwd=cwd))
    assert directory["schema"] == 2
    owners = {(r["component"], i): r["topic"] for r in directory["routes"] for i in r["record_ids"]}
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=cwd).decode().strip()
    groups = {k: {"total":0,"hit":0,"unexpected_topics":0,"returned":0,"misses":[]} for k in ("en", "ru", "negative", "legacy")}
    for i, row in enumerate(panel):
        kind = ("en" if i < 18 else "ru" if i < 36 else "negative" if i < 50 else "legacy") if legacy_panel else row["kind"]
        assert kind in groups
        component, query, expected = row["component"], row["query"], set(row["expected_topics"])
        assert bool(expected) == (kind != "negative")
        request = subprocess.run([str(exe), "find", "auto", component, query], cwd=cwd,
                                 capture_output=True, timeout=30, check=False)
        assert request.returncode == 0, (component, query, request.stderr.decode(errors="replace"))
        packet = json.loads(request.stdout)
        assert packet["scope"] == component and packet["head"] == head
        topics = [owners[(component, record["id"])] for record in packet["knowledge"]]
        assert len(topics) <= 2 and len(topics) == len(set(topics))
        observed = set(topics)
        hit = not observed if kind == "negative" else bool(expected & observed)
        result = groups[kind]
        result["total"] += 1
        result["hit"] += int(hit)
        result["returned"] += len(observed)
        result["unexpected_topics"] += len(observed - expected)
        if not hit:
            result["misses"].append({"component":component,"query":query,"observed":topics})
    # Fixed independent panel: no false result on negatives, no legacy miss,
    # improvement over the literal baseline (zero multi-term answers) in each language.
    # Report misses and extra routes; this is not a claim of full semantic precision.
    quality_pass = groups["en"]["hit"] > 0 and groups["ru"]["hit"] > 0
    print(json.dumps({"schema":"reflexcore.knowledge-search-evaluation.v1","head":head,"groups":groups,"quality_pass":quality_pass,"report_only":report_only},ensure_ascii=True))
    assert groups["negative"]["total"] >= 14 and groups["negative"]["hit"] == groups["negative"]["total"]
    assert groups["legacy"]["hit"] == groups["legacy"]["total"]
    if not report_only:
        assert quality_pass, "Independent retrieval quality gate failed"
    return groups


if __name__ == "__main__":
    name = sys.argv[2] if len(sys.argv) > 2 else "KnowledgeSearchEvaluation.json"
    assert name in {"KnowledgeSearchEvaluation.json", "KnowledgeSearchEvaluationV2.json", "KnowledgeSearchEvaluationV3.json"}
    report_only = sys.argv[3:] == ["--report-quality"]
    assert len(sys.argv) <= 3 or report_only
    evaluate(Path(sys.argv[1]).resolve(strict=True), Path.cwd(), Path(__file__).with_name(name), report_only)
