// Node 24, no browser or network. This tests popup wiring, not Chrome's permission model.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const tick = () => new Promise(resolve => setImmediate(resolve));
const hook = () => ({ addListener() {}, removeListener() {} });

class Control extends EventTarget {
  value = "";
  disabled = false;
  hidden = true;
  replaceChildren() {}
  append() {}
  querySelectorAll() { return []; }
}

test("toolbar submission binds and verifies actions, and Stop wins before dispatch", async t => {
  const html = await readFile(new URL("../browser/chrome/popup.html", import.meta.url), "utf8");
  const controls = new Map(Array.from(html.matchAll(/\bid="([^"]+)"/gu), m => [m[1], new Control()]));
  const control = id => { assert.ok(controls.has(id), "Missing popup element: " + id); return controls.get(id); };
  globalThis.document = { getElementById: control, createElement: () => new Control() };
  globalThis.window = new Control();

  const tab = { id: 71, windowId: 31, active: true, status: "complete", incognito: false,
    url: "http://127.0.0.1:8123/fixture" };
  const id = crypto.randomUUID(), doc = crypto.randomUUID();
  let alreadyOpen = false, holdObservation = false, resume, calls = [];
  globalThis.chrome = {
    extension: { getViews: () => [window] },
    runtime: { connect: () => ({ onMessage: hook(), onDisconnect: hook(), postMessage() {} }) },
    tabs: { query: async () => [tab], get: async () => tab, onUpdated: hook(), onRemoved: hook(),
      onActivated: hook(), onDetached: hook(), onReplaced: hook() },
    storage: { local: { async setAccessLevel() {}, get: async () => ({}) }, onChanged: hook() },
    scripting: { async executeScript({ target, world, func, args: [args] }) {
      let result;
      if (func.name === "pageRequest") {
        result = args.operation === "observe" ? { headings: ["Local"], links: [], complete: true, exactHeadings: true } : true;
      } else {
        assert.equal(func.name, "disclosureRequest");
        assert.equal(world, "ISOLATED");
        assert.deepEqual(target, { tabId: tab.id, documentIds: [doc] });
        assert.equal(args.url, tab.url);
        if (args.operation === "open" || args.operation === "verify") assert.equal(args.id, id);
        calls.push(args.operation);
        if (args.operation === "observe") {
          if (holdObservation) await new Promise(resolve => { resume = resolve; });
          result = { complete: true, controls: [{ id, label: "Delivery", open: alreadyOpen }] };
        } else result = true;
      }
      return [{ frameId: 0, documentId: doc, result }];
    } },
  };
  await import("../browser/chrome/popup.js");
  const stop = () => control("stop").dispatchEvent(new Event("click"));
  t.after(stop);
  await tick();
  assert.equal(control("results").hidden, false);
  async function submit(label) {
    calls = [];
    control("disclosure-goal").value = label;
    control("disclosure-form").dispatchEvent(new Event("submit", { cancelable: true }));
    await tick();
  }
  await t.test("opens and reports verified success", async () => {
    await submit("delivery");
    assert.match(control("disclosure-status").textContent, /Opened.*verified/u);
    assert.deepEqual(calls, ["observe", "open", "verify", "stop"]);
  });
  await t.test("already-open target is verified without dispatching a mutation", async () => {
    alreadyOpen = true;
    await submit("Delivery");
    assert.match(control("disclosure-status").textContent, /already open/u);
    assert.deepEqual(calls, ["observe", "verify", "stop"]);
  });
  await t.test("absent label is not acted on", async () => {
    alreadyOpen = false;
    await submit("Absent");
    assert.match(control("disclosure-status").textContent, /No available/u);
    assert.deepEqual(calls, ["observe", "stop"]);
  });
  await t.test("Stop during observation prevents a later write", async () => {
    holdObservation = true;
    await submit("Delivery");
    assert.equal(typeof resume, "function");
    stop();
    resume();
    await tick();
    assert.deepEqual(calls, ["observe", "stop"]);
    assert.equal(control("results").hidden, true);
  });
});
