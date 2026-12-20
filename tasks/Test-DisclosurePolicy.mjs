import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";
import test from "node:test";

// Load the same ES module Chrome imports; do not rely on Node's .js module default.
const code = await readFile(new URL("../browser/chrome/disclosure-policy.js", import.meta.url));
const { runDisclosureGoal } = await import("data:text/javascript;base64," + code.toString("base64"));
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
