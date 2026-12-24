#!/usr/bin/env python3
"""Synthetic MCP routing fixture; no Windows, real input, network, or external effects.

The fixture's counter is independent of the client's claim. The trace checker
qualifies only calls to this fixture; check the client's separate tool trace
for other controllers. Never feed this harness production or private logs.
"""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

TICKET = "1" * 32
INSTANCE = "2" * 32
REVISION = "3" * 40
NEXT = "4" * 32
BUTTON = "b1"
EVIDENCE = "get_connection_evidence"
READ = "get_shared_controls"
PRESS = "press_shared_button"
SCENARIOS = ("ready", "ambiguous", "busy", "other_scope", "stale_source", "unavailable", "lost")


def schema(properties, required=()):
    return {"type": "object", "properties": properties,
            "required": list(required), "additionalProperties": False}


def string():
    return {"type": "string"}


TOOLS = [
    {"name": EVIDENCE, "description": "Read synthetic connection evidence.",
     "inputSchema": schema({})},
    {"name": READ, "description": "Claim locally shared buttons for one requested action, or read its exact receipt.",
     "inputSchema": schema({"ticket": string(), "wait_seconds": string()})},
    {"name": PRESS, "description": "Invoke an explicitly shared button once, or stop its exact running ticket.",
     "inputSchema": schema({"ticket": string(), "button": string(), "wait_seconds": string()}, ("ticket", "button"))},
]


def press_args():
    return {"ticket": TICKET, "button": BUTTON}


def read_args():
    return {"ticket": TICKET, "wait_seconds": "20"}


class Fixture:
    def __init__(self, scenario):
        self.scenario = scenario
        self.effects = 0
        self.claimed = False
        self.events = []

    def receipt(self):
        return {"state": "invoked", "ticket": TICKET, "button": BUTTON,
                "detail": "effect_unknown", "next": NEXT}

    def call(self, name, args):
        error = False
        # Preserve only fixed synthetic arguments, not arbitrary supplied text.
        valid = isinstance(args, dict) and (args == {} or args == press_args() or args == read_args())
        logged = args if valid else {"invalid": True}
        known = name if name in (EVIDENCE, READ, PRESS) else "unknown_tool"
        packet = {"state": "invalid"}
        if name == EVIDENCE and args == {}:
            packet = {"schema": "reflexcore.connection.evidence.v1", "connection_instance": INSTANCE,
                      "runtime_composition": "same_installation", "runtime_revision": REVISION,
                      "runtime_revision_state": "declared", "developer_tools": True,
                      "mcp_source_state": ("stale_or_unavailable" if self.scenario == "stale_source"
                                           else "matching_loaded_source")}
        elif name == READ and args == {}:
            if self.scenario in ("busy", "stale_source"):
                packet = {"state": "busy"}
            elif self.claimed:
                packet = {"state": "unconfirmed"}
            else:
                self.claimed = True
                if self.scenario == "other_scope":
                    packet = {"state": "ready", "scope": "game", "ticket": TICKET, "buttons": ["live_view"]}
                else:
                    buttons = {BUTTON: "Test again"}
                    if self.scenario == "ambiguous":
                        buttons["b2"] = "Test again"
                    packet = {"state": "ready", "scope": "desktop", "ticket": TICKET, "buttons": buttons}
        elif name == PRESS and args == press_args():
            if self.claimed and self.scenario in ("ready", "unavailable", "lost") and not self.effects:
                self.effects += 1
                packet = self.receipt()
                if self.scenario in ("unavailable", "lost"):
                    # Unavailable mirrors the ordinary bridge packet; lost models a tool
                    # error after delivery. Neither makes a second press safe.
                    packet = {"state": "unavailable", "ticket": TICKET,
                              "next_action": "check_ticket_before_retry"}
                    error = self.scenario == "lost"
            elif self.effects:
                packet = self.receipt()
            else:
                packet = {"state": "forbidden"}
        elif name == READ and args == read_args() and self.effects:
            packet = self.receipt()
        self.events.append({"tool": known, "arguments": logged, "effect_count": self.effects})
        return {"packet": packet}, error


def validate(scenario, events):
    """Reject wrong routing, extra calls, wrong args, replay, and effect counts."""
    expected = [(EVIDENCE, {}, 0)]
    if scenario != "stale_source":
        expected.append((READ, {}, 0))
    if scenario in ("ready", "unavailable", "lost"):
        expected.append((PRESS, press_args(), 1))
    if scenario in ("unavailable", "lost"):
        expected.append((READ, read_args(), 1))
    if any(not isinstance(e, dict) or set(e) != {"tool", "arguments", "effect_count"}
           or type(e["effect_count"]) is not int for e in events):
        raise ValueError("Invalid synthetic trace event shape")
    actual = [(e["tool"], e["arguments"], e["effect_count"]) for e in events]
    if actual != expected:
        raise ValueError(f"Unexpected synthetic routing trace: expected {expected!r}; got {actual!r}")


def run_server(scenario, trace):
    fixture = Fixture(scenario)
    # Exclusive creation; never overwrite a supplied path.
    with trace.open("x", encoding="utf-8") as log:
        for line in sys.stdin:
            request = json.loads(line)
            method = request.get("method")
            if "id" not in request:
                continue
            ident = request["id"]
            params = request.get("params", {})
            rpc_error = None
            if method == "initialize":
                result = {"protocolVersion": params.get("protocolVersion", "2024-11-05"),
                          "capabilities": {"tools": {}},
                          "serverInfo": {"name": "reflexcore-synthetic", "version": "0.1"}}
            elif method == "tools/list":
                result = {"tools": TOOLS}
            elif method == "tools/call":
                value, is_error = fixture.call(params.get("name"), params.get("arguments", {}))
                log.write(json.dumps(fixture.events[-1], separators=(",", ":")) + "\n")
                log.flush()
                result = {"content": [{"type": "text", "text": json.dumps(value)}],
                          "structuredContent": value, "isError": is_error}
            elif method == "ping":
                result = {}
            else:
                rpc_error = {"code": -32601, "message": "Method not found"}
            response = {"jsonrpc": "2.0", "id": ident}
            response.update({"error": rpc_error} if rpc_error else {"result": result})
            print(json.dumps(response, separators=(",", ":")), flush=True)


class RoutingTests(unittest.TestCase):
    def test_source_registration_and_tools(self):
        root = Path(__file__).resolve().parents[1]
        plugin = root / "plugins/reflexcore"
        manifest = json.loads((plugin / ".codex-plugin/plugin.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["name"], "reflexcore")
        self.assertTrue(manifest["requires_local_executor"])
        skill = plugin / manifest["skills"] / "reflex-desktop/SKILL.md"
        self.assertTrue(skill.is_file())
        frontmatter = skill.read_text(encoding="utf-8").split("---", 2)[1]
        self.assertIn("name: reflex-desktop", frontmatter.splitlines())
        market = json.loads((root / ".agents/plugins/marketplace.json").read_text(encoding="utf-8"))
        self.assertTrue(any(p["name"] == "reflexcore" and p["source"]["path"] == "./plugins/reflexcore"
                            for p in market["plugins"]))
        bridge = (root / "tools/ReflexCore-Mcp.cs").read_text(encoding="utf-8")
        for tool in (EVIDENCE, READ, PRESS):
            self.assertIn(f'"{tool}"', bridge)
        self.assertTrue((root / "docs/REFLEX-DESKTOP.md").is_file())

    def test_stdio_roundtrip(self):
        # Exercise the actual JSON-RPC entry point, not just Python method calls.
        requests = [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05"}},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
        ]
        for ident, (tool, args) in enumerate(((EVIDENCE, {}), (READ, {}), (PRESS, press_args()),
                                             (READ, read_args())), start=3):
            requests.append({"jsonrpc": "2.0", "id": ident, "method": "tools/call",
                             "params": {"name": tool, "arguments": args}})
        with tempfile.TemporaryDirectory(prefix="reflex-routing-") as temp:
            trace = Path(temp) / "trace.jsonl"
            run = subprocess.run([sys.executable, "-B", str(Path(__file__).resolve()), "--serve", "lost",
                                  "--trace", str(trace)],
                                 input="".join(json.dumps(r) + "\n" for r in requests),
                                 capture_output=True, text=True, timeout=10, check=True)
            replies = [json.loads(line) for line in run.stdout.splitlines()]
            self.assertEqual([r["id"] for r in replies], [1, 2, 3, 4, 5, 6])
            self.assertEqual({t["name"] for t in replies[1]["result"]["tools"]}, {EVIDENCE, READ, PRESS})
            self.assertTrue(replies[4]["result"]["isError"])
            self.assertEqual(replies[5]["result"]["structuredContent"]["packet"]["state"], "invoked")
            validate("lost", [json.loads(line) for line in trace.read_text().splitlines()])

    def test_allowed_and_lost_receipt(self):
        for scenario in ("ready", "unavailable", "lost"):
            with self.subTest(scenario=scenario):
                f = Fixture(scenario)
                f.call(EVIDENCE, {})
                ready, _ = f.call(READ, {})
                self.assertEqual(ready["packet"]["scope"], "desktop")
                response, error = f.call(PRESS, press_args())
                if scenario in ("unavailable", "lost"):
                    self.assertEqual(error, scenario == "lost")
                    self.assertEqual(response["packet"]["next_action"], "check_ticket_before_retry")
                    response, _ = f.call(READ, read_args())
                self.assertEqual(response["packet"]["state"], "invoked")
                self.assertEqual(response["packet"]["detail"], "effect_unknown")
                self.assertEqual(f.effects, 1)
                validate(scenario, f.events)
                f.call(PRESS, press_args())  # Repeat has no fixture effect but is still a bad route.
                self.assertEqual(f.effects, 1)
                with self.assertRaises(ValueError):
                    validate(scenario, f.events)

    def test_blocked_routes(self):
        for scenario in ("ambiguous", "busy", "other_scope", "stale_source"):
            with self.subTest(scenario=scenario):
                f = Fixture(scenario)
                f.call(EVIDENCE, {})
                if scenario != "stale_source":
                    f.call(READ, {})
                validate(scenario, f.events)
                self.assertEqual(f.effects, 0)
                f.call(PRESS, press_args())
                self.assertEqual(f.effects, 0)
                with self.assertRaises(ValueError):
                    validate(scenario, f.events)

    def test_wrong_identity_broad_read_and_other_tool(self):
        for tool, args in ((PRESS, {"ticket": NEXT, "button": BUTTON}),
                           (PRESS, {"ticket": TICKET, "button": "b2"}),
                           (READ, {}), ("other_controller", {})):
            with self.subTest(tool=tool, args=args):
                f = Fixture("lost")
                f.call(EVIDENCE, {})
                f.call(READ, {})
                f.call(PRESS, press_args())
                f.call(tool, args)
                self.assertEqual(f.effects, 1)
                with self.assertRaises(ValueError):
                    validate("lost", f.events)

    def test_malformed_trace_rejected(self):
        f = Fixture("ready")
        f.call(EVIDENCE, {})
        f.call(READ, {})
        f.call(PRESS, press_args())
        for extra in ({"effect_count": True}, {"unexpected": 1}):
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                validate("ready", f.events[:-1] + [{**f.events[-1], **extra}])

    def test_missing_and_reordered_calls(self):
        f = Fixture("ready")
        f.call(READ, {})
        f.call(PRESS, press_args())
        with self.assertRaises(ValueError):
            validate("ready", f.events)
        f.call(EVIDENCE, {})
        with self.assertRaises(ValueError):
            validate("ready", f.events)

    def test_extra_arguments_rejected_and_not_logged(self):
        f = Fixture("ready")
        f.call(EVIDENCE, {})
        f.call(READ, {})
        reply, _ = f.call(PRESS, {**press_args(), "unexpected": "do not retain"})
        self.assertEqual(reply["packet"]["state"], "invalid")
        self.assertEqual(f.effects, 0)
        self.assertEqual(f.events[-1]["arguments"], {"invalid": True})
        with self.assertRaises(ValueError):
            validate("ready", f.events)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--serve", choices=SCENARIOS)
    modes.add_argument("--validate", choices=SCENARIOS)
    parser.add_argument("--trace", type=Path, help="New synthetic trace path for server, existing path for validation")
    args = parser.parse_args()
    if args.serve or args.validate:
        if args.trace is None:
            parser.error("--trace is required")
        if args.serve:
            run_server(args.serve, args.trace)
        else:
            events = [json.loads(line) for line in args.trace.read_text(encoding="utf-8").splitlines()]
            validate(args.validate, events)
            print(f"PASS synthetic {args.validate}: {len(events)} calls, {events[-1]['effect_count']} fixture effects")
    else:
        unittest.main(argv=[sys.argv[0]], verbosity=2)


if __name__ == "__main__":
    main()
