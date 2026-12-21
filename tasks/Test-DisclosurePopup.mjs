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
  const doc = crypto.randomUUID();
  const ids = Array.from({ length: 3 }, () => crypto.randomUUID());
  const extraId = crypto.randomUUID();
  let labels = ["Delivery"], verify = true, allowBegin = true;
  let visibleReceipt = { status: "absent" }, submittedGoal;
  let alreadyOpen = false, holdObservation = false, resume, calls = [];
  let expectPathMode = false, expectDiscoveryMode = false, stage = 0, session;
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
        assert.equal(args.pathMode, expectPathMode ? true : undefined);
        assert.equal(args.discoveryMode, expectDiscoveryMode ? true : undefined);
        session ??= args.session;
        assert.equal(args.session, session);
        if (["open", "verify", "advance"].includes(args.operation)) assert.equal(args.id, ids[stage]);
        if (["begin", "locate-visible"].includes(args.operation)) assert.equal(args.id, undefined);
        if (["open-visible", "verify-visible"].includes(args.operation)) assert.equal(args.id, extraId);
        assert.equal(args.goal, args.operation === "locate-visible" ? submittedGoal : undefined);
        calls.push(args.operation);
        if (args.operation === "locate-visible") {
          result = visibleReceipt;
        } else if (args.operation === "observe") {
          if (holdObservation) await new Promise(resolve => { resume = resolve; });
          const choices = labels[stage] === undefined ? [] : [labels[stage]].flat();
          result = { complete: true, controls: choices.map((label, index) =>
            ({ id: index === 0 ? ids[stage] : extraId, label, open: alreadyOpen,
              ...(expectDiscoveryMode ? { hasChild: stage === 0 } : {}) })) };
        } else {
          if (args.operation === "advance") stage++;
          result = ["verify", "verify-visible"].includes(args.operation) ? verify : args.operation === "begin" ? allowBegin : true;
        }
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
    stage = 0;
    session = undefined;
    submittedGoal = label;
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
  function setMode(mode) {
    expectPathMode = mode !== "single";
    expectDiscoveryMode = mode === "discovery";
    const showPath = mode === "nested";
    control("disclosure-mode").value = mode;
    control("disclosure-mode").dispatchEvent(new Event("change"));
    assert.equal(control("disclosure-path-fields").hidden, !showPath);
    assert.equal(control("disclosure-child").required, showPath);
    assert.equal(control("disclosure-child").disabled, !showPath);
    assert.equal(control("disclosure-discovery-note").hidden, mode !== "discovery");
  }
  await t.test("nested fields drive one three-stage path with one bound session", async () => {
    setMode("nested");
    labels = ["Delivery", "Parcel > tracking", "History"];
    control("disclosure-child").value = labels[1];
    control("disclosure-grandchild").value = labels[2];
    await submit(labels[0]);
    assert.match(control("disclosure-status").textContent, /Verified all 3 sections/u);
    assert.deepEqual(calls, ["begin", "observe", "open", "verify", "advance", "observe", "open", "verify",
      "advance", "observe", "open", "verify", "stop"]);
  });
  await t.test("partial nested path reports verified progress and leaves effects explicit", async () => {
    labels = ["Delivery"];
    control("disclosure-child").value = "Missing";
    control("disclosure-grandchild").value = "";
    await submit(labels[0]);
    assert.match(control("disclosure-status").textContent, /Verified 1 of 2 sections/u);
    assert.match(control("disclosure-status").textContent, /Sections may have opened/u);
    assert.deepEqual(calls, ["begin", "observe", "open", "verify", "advance", "observe", "stop"]);
  });
  await t.test("an unverified nested write is not counted as success", async () => {
    verify = false;
    await submit(labels[0]);
    assert.match(control("disclosure-status").textContent, /Verified 0 of 2 sections/u);
    assert.match(control("disclosure-status").textContent, /Sections may have opened/u);
    assert.deepEqual(calls, ["begin", "observe", "open", "verify", "stop"]);
    verify = true;
  });
  await t.test("refused nested initialization stops before observation or any write", async () => {
    allowBegin = false;
    await submit(labels[0]);
    assert.match(control("disclosure-status").textContent, /Verified 0 of 2 sections/u);
    assert.doesNotMatch(control("disclosure-status").textContent, /may have opened/u);
    assert.deepEqual(calls, ["begin", "stop"]);
    allowBegin = true;
  });
  await t.test("explicit goal-only mode searches a verified intermediary with only one submitted label", async () => {
    setMode("discovery");
    assert.match(html, /may open up to two sections/u);
    labels = ["Delivery", "Parcel details"];
    await submit(labels[1]);
    assert.equal(control("disclosure-status").textContent, "Found and verified the requested section.");
    assert.deepEqual(calls, ["begin", "locate-visible", "observe", "open", "verify", "advance", "observe", "open", "verify", "stop"]);
  });
  await t.test("discovery never writes when multiple intermediate choices are visible", async () => {
    labels = [["Parcel Delivery", "Parcel Analytics"]];
    await submit("Parcel details");
    assert.equal(control("disclosure-status").textContent,
      "Stopped: more than one section could match or continue the search.");
    assert.deepEqual(calls, ["begin", "locate-visible", "observe", "stop"]);
  });
  await t.test("discovery distinguishes a verified intermediary from an unfound target", async () => {
    labels = ["Delivery"];
    await submit("Unseen");
    assert.match(control("disclosure-status").textContent, /Verified 1 section on the way/u);
    assert.match(control("disclosure-status").textContent, /Sections may have opened/u);
    assert.doesNotMatch(control("disclosure-status").textContent, /Found and verified/u);
    assert.deepEqual(calls, ["begin", "locate-visible", "observe", "open", "verify", "advance", "observe", "stop"]);
  });
  await t.test("unique visible exact target writes once without walking preopened branches", async () => {
    visibleReceipt = { status: "found", id: extraId, open: false, depth: 3 };
    await submit("  CAFE\u0301 parcel  ");
    assert.equal(control("disclosure-status").textContent, "Found and verified the requested section.");
    assert.deepEqual(calls, ["begin", "locate-visible", "open-visible", "verify-visible", "stop"]);
  });
  await t.test("duplicate visible exact targets stop without fallback or mutation", async () => {
    visibleReceipt = { status: "ambiguous" };
    await submit("Parcel details");
    assert.equal(control("disclosure-status").textContent,
      "Stopped: more than one section could match or continue the search.");
    assert.deepEqual(calls, ["begin", "locate-visible", "stop"]);
  });
  await t.test("failed visible readback reports possible physical effects, not success", async () => {
    visibleReceipt = { status: "found", id: extraId, open: false, depth: 2 };
    verify = false;
    await submit("Parcel details");
    assert.match(control("disclosure-status").textContent, /could not be verified/u);
    assert.match(control("disclosure-status").textContent, /Sections may have opened/u);
    assert.deepEqual(calls, ["begin", "locate-visible", "open-visible", "verify-visible", "stop"]);
    verify = true;
  });
  await t.test("single labels still accept > literally and ignore disabled path fields", async () => {
    setMode("single");
    labels = ["Parcel > tracking"];
    await submit(labels[0]);
    assert.match(control("disclosure-status").textContent, /Opened.*verified/u);
    assert.deepEqual(calls, ["observe", "open", "verify", "stop"]);
    labels = ["Delivery"];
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
