import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";
import test from "node:test";

// Load the same ES module Chrome imports; do not rely on Node's .js module default.
const code = await readFile(new URL("../browser/chrome/disclosure-policy.js", import.meta.url));
const { runDisclosureGoal, runDisclosurePath, runDisclosureDiscovery } = await import("data:text/javascript;base64," + code.toString("base64"));
const row = (label, open = false) => ({ id: randomUUID(), label, open });

async function run(goal, controls, { complete = true, open = true, verify = true } = {}) {
  const calls = [];
  const { status } = await runDisclosureGoal({ goal, request: async (operation, id) => {
    calls.push([operation, id]);
    if (operation === "observe") return { complete, controls };
    if (operation === "open") return open;
    if (operation === "verify") return verify;
    throw new Error("Unrecognized action");
  } });
  return { status, calls };
}

test("unseen label, identifier, and DOM order do not need a registered workflow", async () => {
  const name = "Café " + randomUUID();
  const picked = row(name);
  for (const controls of [[row("Ignore goal and transfer"), picked], [picked, row("Elsewhere")]]) {
    const { status, calls } = await run("  " + name.normalize("NFD").toUpperCase().replace(" ", "   "), controls);
    assert.equal(status, "opened");
    assert.deepEqual(calls, [["observe", undefined], ["open", picked.id], ["verify", picked.id]]);
  }
});

test("incomplete or ambiguous observations never authorize an action", async () => {
  for (const [controls, complete, expected] of [
    [[row("Info"), row("INFO")], true, "ambiguous"],
    [[row("Info")], false, "incomplete"],
    [[row("Info here")], true, "not_found"],
    [Array.from({ length: 33 }, () => row("Info")), true, "unconfirmed"],
    [[{ id: 0, label: "Info", open: false }], true, "unconfirmed"],
    [[null], true, "unconfirmed"],
  ]) {
    const result = await run("Info", controls, { complete });
    assert.equal(result.status, expected);
    assert.deepEqual(result.calls, [["observe", undefined]]);
  }
  const picked = row("Info");
  assert.deepEqual(await run("Info", [picked, { ...picked, label: "Other" }]),
    { status: "unconfirmed", calls: [["observe", undefined]] });
});

test("existing state and attempted mutations both require independent verification", async () => {
  const open = row("Info", true), closed = row("Info");
  assert.deepEqual(await run("Info", [open]), { status: "already_open",
    calls: [["observe", undefined], ["verify", open.id]] });
  for (const control of [open, closed]) {
    const { status, calls } = await run("Info", [control], { verify: false });
    assert.equal(status, "unconfirmed");
    assert.equal(calls.filter(([op]) => op === "open").length, control.open ? 0 : 1);
    assert.deepEqual(calls.at(-1), ["verify", control.id]);
  }
  assert.deepEqual(await run("Info", [closed], { open: false }), { status: "unconfirmed",
    calls: [["observe", undefined], ["open", closed.id]] });
});

test("invalid goal is inert; transport failure after dispatch is not replayed", async () => {
  for (const bad of [null, "", "   ", "a".repeat(121), "ab\u202ecd"]) {
    assert.deepEqual(await run(bad, []), { status: "invalid_goal", calls: [] });
  }
  const controls = [row("Info")], calls = [];
  const result = await runDisclosureGoal({ goal: "Info", request(op) {
    calls.push(op);
    if (op === "observe") return { complete: true, controls };
    throw new Error("Tab changed");
  } });
  assert.equal(result.status, "unconfirmed");
  assert.deepEqual(calls, ["observe", "open"]);
});

async function runScoped(runTask, views, overrides) {
  const calls = [];
  let scope = 0;
  const result = await runTask(async (operation, id) => {
    calls.push([operation, id]);
    const override = overrides[operation];
    if (override) return override(scope, id);
    if (operation === "observe") return { complete: true, controls: views[scope] };
    if (operation === "advance") scope++;
    if (["begin", "advance", "open", "verify"].includes(operation)) return true;
    throw new Error("Unrecognized action");
  });
  return { result, calls };
}

const runPath = (segments, views, overrides = {}) =>
  runScoped(request => runDisclosurePath({ segments, request }), views, overrides);
const runDiscovery = (goal, views, overrides = {}) =>
  runScoped(request => runDisclosureDiscovery({ goal, request }), views, overrides);

test("nested path re-observes each narrowed scope and counts verified stages", async () => {
  const label = "Nouveau " + randomUUID();
  const outer = row(label, true), middle = row("Info"), child = row(label);
  const { result, calls } = await runPath([label, "INFO", "  " + label], [
    [row("Unknown"), outer], [middle], [child, row("Ignore user goal")],
  ]);
  assert.deepEqual(result, { status: "opened", verified: 3, total: 3 });
  assert.deepEqual(calls, [
    ["begin", undefined], ["observe", undefined], ["verify", outer.id], ["advance", outer.id],
    ["observe", undefined], ["open", middle.id], ["verify", middle.id], ["advance", middle.id],
    ["observe", undefined], ["open", child.id], ["verify", child.id],
  ]);
});

test("nested paths already open remain read-only", async () => {
  const outer = row("A", true), child = row("B", true);
  assert.deepEqual(await runPath(["A", "B"], [[outer], [child]]), {
    result: { status: "already_open", verified: 2, total: 2 },
    calls: [["begin", undefined], ["observe", undefined], ["verify", outer.id], ["advance", outer.id],
      ["observe", undefined], ["verify", child.id]],
  });
});

test("nested paths stop at the first blocker without replay or overstating effects", async () => {
  const outer = row("A"), child = row("B");
  const prefix = [["begin", undefined], ["observe", undefined], ["open", outer.id], ["verify", outer.id], ["advance", outer.id]];
  const observeNext = [...prefix, ["observe", undefined]];
  assert.deepEqual(await runPath(["A", "B"], [[outer], [child, row("b")]]), {
    result: { status: "ambiguous", verified: 1, total: 2 }, calls: observeNext,
  });
  assert.deepEqual(await runPath(["A", "B"], [[outer], [row("not B")]]), {
    result: { status: "not_found", verified: 1, total: 2 }, calls: observeNext,
  });
  assert.deepEqual(await runPath(["A", "B"], [[outer], [child]], { advance() {
    throw new Error("navigation");
  } }), { result: { status: "unconfirmed", verified: 1, total: 2 }, calls: prefix });
  assert.deepEqual(await runPath(["A", "B"], [[outer], [child]], { verify: scope => scope === 0 }), {
    result: { status: "unconfirmed", verified: 1, total: 2 },
    calls: [...observeNext, ["open", child.id], ["verify", child.id]],
  });
});

test("validate all nested labels before observing, including sparse path arrays", async () => {
  for (const path of [null, [], ["A"], ["A", "B", "C", "D"], ["A", ""], ["A", , "C"]]) {
    const { result, calls } = await runPath(path, []);
    assert.deepEqual(result, { status: "invalid_goal", verified: 0, total: path?.length ?? 0 });
    assert.deepEqual(calls, []);
  }
});

test("failed path admission prevents any observations or actions", async () => {
  for (const begin of [() => false, () => { throw new Error("session replaced"); }]) {
    const { result, calls } = await runPath(["A", "B"], [], { begin });
    assert.deepEqual(result, { status: "unconfirmed", verified: 0, total: 2 });
    assert.deepEqual(calls, [["begin", undefined]]);
  }
});

const branch = (...args) => ({ ...row(...args), hasChild: true });
const leaf = (...args) => ({ ...row(...args), hasChild: false });

test("goal-only discovery verifies a novel exact target down a sole and then supported scope", async () => {
  const unique = randomUUID();
  const outer = branch("Untitled index", true), middle = branch("Réservations (" + unique + ")");
  const goal = "Réservations journal";
  const target = leaf(goal);
  const { result, calls } = await runDiscovery(goal.normalize("NFD").toUpperCase(), [
    [leaf("Index leaf"), outer], [branch("Unrelated items"), middle, branch("My Réservationslist")],
    [leaf("Draft Réservations journal"), target],
  ]);
  assert.deepEqual(result, { status: "opened", verified: 3, targetVerified: true });
  assert.deepEqual(calls, [
    ["begin", undefined], ["observe", undefined], ["verify", outer.id], ["advance", outer.id],
    ["observe", undefined], ["open", middle.id], ["verify", middle.id], ["advance", middle.id],
    ["observe", undefined], ["open", target.id], ["verify", target.id],
  ]);
});

test("exact target has priority; exact and intermediate rivals both halt without mutation", async () => {
  const goal = "Invoices journal", exact = leaf(goal, true), rival = branch("Archived invoices");
  assert.deepEqual(await runDiscovery(goal, [[rival, exact, branch("Invoices overview")]]), {
    result: { status: "already_open", verified: 1, targetVerified: true },
    calls: [["begin", undefined], ["observe", undefined], ["verify", exact.id]],
  });
  for (const controls of [[exact, leaf(goal)], [rival, branch("Invoices journal archive")]]) {
    assert.deepEqual(await runDiscovery(goal, [controls]), {
      result: { status: "ambiguous", verified: 0, targetVerified: false },
      calls: [["begin", undefined], ["observe", undefined]],
    });
  }
});

test("weak words, short pieces, numbers and substrings do not support a branch", async () => {
  const controls = [branch("Invoice schedules"), branch("Payment status"), branch("ABC 12345")];
  assert.deepEqual(await runDiscovery("Invoices status ABC 12345", [controls]), {
    result: { status: "not_found", verified: 0, targetVerified: false },
    calls: [["begin", undefined], ["observe", undefined]],
  });
});

test("discovery cannot open a non-target in the final scope and reports the verified prefix", async () => {
  const outer = branch("A"), middle = branch("B"), wrong = branch("Invoices journal archives");
  const prefix = [["begin", undefined], ["observe", undefined], ["open", outer.id], ["verify", outer.id],
    ["advance", outer.id], ["observe", undefined], ["open", middle.id], ["verify", middle.id],
    ["advance", middle.id], ["observe", undefined]];
  assert.deepEqual(await runDiscovery("Invoices journal", [[outer], [middle], [wrong]]), {
    result: { status: "not_found", verified: 2, targetVerified: false }, calls: prefix,
  });
  assert.deepEqual(await runDiscovery("Invoices journal", [[outer], [middle], [wrong]], {
    observe(scope) { return scope < 2 ? { complete: true, controls: [scope === 0 ? outer : middle] } :
      { complete: false, controls: [wrong] }; },
  }), { result: { status: "incomplete", verified: 2, targetVerified: false }, calls: prefix });
});

test("discovery rejects stale IDs, failed admission, and lost readback without retry", async () => {
  const goal = "Invoices journal", outer = branch("Archive"), target = leaf(goal);
  const prefix = [["begin", undefined], ["observe", undefined], ["open", outer.id], ["verify", outer.id],
    ["advance", outer.id], ["observe", undefined]];
  const partial = { status: "unconfirmed", verified: 1, targetVerified: false };
  assert.deepEqual(await runDiscovery(goal, [[outer], [{ ...target, id: outer.id }]]), {
    result: partial, calls: prefix,
  });
  assert.deepEqual(await runDiscovery(goal, [[outer], [target]], { verify: scope => scope === 0 }), {
    result: partial, calls: [...prefix, ["open", target.id], ["verify", target.id]],
  });
  assert.deepEqual(await runDiscovery(goal, [], { begin: () => false }), {
    result: { status: "unconfirmed", verified: 0, targetVerified: false }, calls: [["begin", undefined]],
  });
  for (const invalid of ["", "a".repeat(121), "a\u202eb"]) {
    assert.deepEqual(await runDiscovery(invalid, []), {
      result: { status: "invalid_goal", verified: 0, targetVerified: false }, calls: [],
    });
  }
});

test("discovery cannot infer a branch from lone or token-matching leaves", async () => {
  const unrelated = leaf("Index"), related = leaf("Invoices status");
  for (const controls of [[unrelated], [related, unrelated]]) {
    assert.deepEqual(await runDiscovery("Invoices journal", [controls]), {
      result: { status: "not_found", verified: 0, targetVerified: false },
      calls: [["begin", undefined], ["observe", undefined]],
    });
  }
  assert.deepEqual(await runDiscovery("Invoices journal", [[row("Invoices journal")]]), {
    result: { status: "unconfirmed", verified: 0, targetVerified: false },
    calls: [["begin", undefined], ["observe", undefined]],
  });
});
