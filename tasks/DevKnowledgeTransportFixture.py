"""Owned Test-DevResume differential: pinned observer vs actual MCP byte transport.

This script neither creates nor alters a catalogue and never operates Studio.
Run only from the isolated, synthetic committed fixture created by Test-DevResume.
"""
import json
import os
import pathlib
import subprocess
import sys


def classify(packet, scope, commit, *, tool_error=False):
    if tool_error:
        return "tool-error"
    if not isinstance(packet, dict):
        return "missing-packet"
    if "knowledge" in (packet.get("details_omitted") or []):
        return "knowledge-omitted"
    if packet.get("task"):
        return "unexpected-task"
    if packet.get("scope") != scope:
        return "wrong-scope"
    records = packet.get("knowledge")
    if not isinstance(records, list):
        return "missing-knowledge"
    if len(records) != (1 if scope == "universal" else 0):
        return "wrong-count"
    if not records:
        return "ok"
    record = records[0]
    if not isinstance(record, dict) or record.get("id") != "fixture-report-01":
        return "wrong-record"
    if record.get("status") != "historical":
        return "wrong-status"
    if record.get("commit") != commit:
        return "wrong-commit"
    return "ok"


def report(label, result):
    print(f"{'PASS' if result == 'ok' else 'FAIL'} {label}: {result}", flush=True)
    return result == "ok"


def direct(observer, root, scope, query, commit):
    try:
        completed = subprocess.run(
            [str(observer), "find", "auto", scope, query], cwd=root,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=30, check=False,
        )
        if completed.returncode:
            return f"observer-exit-{completed.returncode}"
        return classify(json.loads(completed.stdout), scope, commit)
    except (OSError, ValueError, subprocess.TimeoutExpired) as exc:
        return type(exc).__name__


def mcp(root, cases, commit):
    try:
        branch = subprocess.check_output(
            ["git", "symbolic-ref", "--short", "HEAD"], cwd=root, timeout=15
        ).decode("ascii").strip()
        messages = [
            json.dumps({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                        "params": {"protocolVersion": "2025-06-18"}}),
            json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        ]
        for number, (_, scope, query, escaped) in enumerate(cases, 2):
            messages.append(json.dumps(
                {"jsonrpc": "2.0", "id": number, "method": "tools/call",
                 "params": {"name": "get_development_context", "arguments": {
                     "cwd": str(root), "branch": branch, "component": scope,
                     "recovery_mode": "lookup", "memory_query": query}}},
                ensure_ascii=escaped, separators=(",", ":"),
            ))
        completed = subprocess.run(
            ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass",
             "-File", str(root / "tools/ReflexCore-Mcp.ps1"), "-DeveloperTools"],
            cwd=root, env={**os.environ, "PSModulePath": str(root)},
            input=("\n".join(messages) + "\n").encode("utf-8"),
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=120, check=False,
        )
        if completed.returncode:
            return [f"launcher-exit-{completed.returncode}"] * len(cases)
        responses = {}
        for line in completed.stdout.decode("utf-8-sig").splitlines():
            reply = json.loads(line)
            number = reply["id"]
            if number in responses:
                return ["duplicate-response"] * len(cases)
            responses[number] = reply
        if set(responses) != set(range(1, len(cases) + 2)) or "result" not in responses[1]:
            return ["unexpected-response-set"] * len(cases)
        results = []
        for number, (_, scope, _, _) in enumerate(cases, 2):
            reply = responses[number]
            result = reply.get("result")
            if not isinstance(result, dict):
                results.append("rpc-error")
                continue
            structured = result.get("structuredContent")
            packet = structured.get("packet") if isinstance(structured, dict) else None
            results.append(classify(packet, scope, commit, tool_error=result.get("isError")))
        return results
    except (OSError, ValueError, KeyError, TypeError, subprocess.TimeoutExpired) as exc:
        return [type(exc).__name__] * len(cases)


def main():
    observer, root = map(pathlib.Path, sys.argv[1:3])
    commit = sys.argv[3]
    russian = "\u043e\u0447\u0435\u0440\u0435\u0434\u044c \u043a\u044d\u0448"
    cases = [
        ("direct exact ID", "universal", "fixture-report-01"),
        ("direct English terms", "universal", "queue cache"),
        ("direct Cyrillic terms", "universal", russian),
        ("direct Cyrillic foreign scope", "bridge", russian),
    ]
    passed = [report(label, direct(observer, root, scope, query, commit))
              for label, scope, query in cases]
    wire_cases = [
        ("MCP exact ID", "universal", "fixture-report-01", True),
        ("MCP English terms", "universal", "queue cache", True),
        ("MCP escaped Cyrillic", "universal", russian, True),
        ("MCP raw UTF-8 Cyrillic", "universal", russian, False),
        ("MCP raw UTF-8 foreign scope", "bridge", russian, False),
    ]
    passed.extend(report(case[0], result) for case, result in
                  zip(wire_cases, mcp(root, wire_cases, commit)))
    return 0 if all(passed) else 1


if __name__ == "__main__":
    sys.exit(main())
