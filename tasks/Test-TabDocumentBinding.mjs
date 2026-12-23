// Exercise the shared browser identity/lease authority using a counted adapter.
// The real Chrome toolbar and activeTab checks remain in Test-ChromeLocalPage.
import assert from "node:assert/strict";
import test from "node:test";
import { TabChanged, TabTarget } from "../browser/chrome/tab-document.js";

const tab = { id: 21, windowId: 7, url: "http://127.0.0.1:8123/fixture",
  active: true, incognito: false, status: "complete" };
const doc = "abc", replacement = "xyz";
const observed = () => true;
const cleanup = () => true;
const tick = () => new Promise(resolve => setImmediate(resolve));
function event() {
  const handlers = new Set();
  return { addListener: fn => handlers.add(fn), removeListener: fn => handlers.delete(fn),
    emit: (...args) => [...handlers].forEach(fn => fn(...args)), count: () => handlers.size };
}

function fixture() {
  let current = tab;
  const calls = [];
  const windows = { onUpdated: event(), onRemoved: event(), onDetached: event(), onReplaced: event(), onActivated: event() };
  let reply = async () => [{ frameId: 0, documentId: doc, result: true }];
  globalThis.chrome = {
    tabs: { ...windows, get: async () => current },
    scripting: { executeScript: async request => { calls.push(request); return reply(request); } },
  };
  return { calls, events: windows, replaceTab: value => current = { ...tab, ...value },
    reply: fn => reply = fn, target: new TabTarget(tab) };
}

test("all callers require the active, loaded non-incognito tab in the exact window and URL", async () => {
  const f = fixture();
  for (const change of [{ id: 22 }, { active: false }, { incognito: true }, { windowId: 17 },
    { status: "loading" }, { pendingUrl: tab.url }, { url: tab.url + "#changed" }, { url: undefined }]) {
    f.replaceTab(change);
    await assert.rejects(f.target.check(), TabChanged);
  }
  f.replaceTab({});
  assert.deepEqual(await f.target.check(), tab);
  const worker = new TabTarget({ id: tab.id, windowId: tab.windowId }, { acquireUrl: true });
  assert.equal(worker.url, undefined);
  await worker.check();
  assert.equal(worker.url, tab.url);
  f.replaceTab({ url: tab.url + "#changed" });
  await assert.rejects(worker.check(), TabChanged);
  f.replaceTab({ url: undefined });
  const countsOnly = new TabTarget({ ...tab, url: undefined });
  assert.equal((await countsOnly.check()).url, undefined);
  assert.throws(() => countsOnly.document(), /binding unavailable/iu);
});

test("cancelled tab checks discard a late result without acquiring its URL", async () => {
  fixture();
  let resolve;
  chrome.tabs.get = () => new Promise(done => resolve = done);
  const target = new TabTarget({ id: tab.id, windowId: tab.windowId }, { acquireUrl: true });
  const abort = new AbortController();
  const waiting = target.check(abort.signal);
  abort.abort();
  resolve(tab);
  await assert.rejects(waiting, { name: "AbortError" });
  assert.equal(target.url, undefined);
});

test("popup and watch share navigation/removal/move invalidation while deactivation is policy-specific", () => {
  for (const [name, args, expected] of [
    ["onUpdated", [tab.id, { url: tab.url }], "changed"],
    ["onUpdated", [tab.id, { status: "loading" }], "changed"],
    ["onRemoved", [tab.id], "closed"],
    ["onDetached", [tab.id, { oldWindowId: tab.windowId }], "changed"],
    ["onReplaced", [42, tab.id], "changed"],
    ["onActivated", [{ tabId: 41, windowId: tab.windowId }], "deactivated"],
  ]) {
    const f = fixture(), popup = [], watch = [];
    const dispose = f.target.onLoss(reason => popup.push(reason));
    const disposeWatch = f.target.onLoss(reason => watch.push(reason), { keepOnDeactivation: true });
    f.events.onActivated.emit({ tabId: 42, windowId: 92 });
    f.events.onUpdated.emit(tab.id + 1, { status: "loading" });
    f.events.onUpdated.emit(tab.id, { status: "complete" });
    assert.deepEqual(popup, []);
    assert.deepEqual(watch, []);
    f.events[name].emit(...args);
    f.events[name].emit(...args);
    assert.deepEqual(popup, [expected]);
    assert.deepEqual(watch, expected === "deactivated" ? [] : [expected]);
    dispose();
    disposeWatch();
    assert.ok(Object.values(f.events).every(e => e.count() === 0));
  }
});

test("one isolated top-document acquisition, subsequent requests and new disclosure lease stay pinned", async () => {
  const { target, calls } = fixture();
  const headings = target.document({ func: cleanup, args: ["heading session"] });
  assert.equal(await headings.request(observed, ["observe"], { valid: value => value === true }), true);
  assert.deepEqual(calls.shift(), { target: { tabId: tab.id, frameIds: [0] }, world: "ISOLATED",
    func: observed, args: ["observe"] });
  const disclosure = headings.fork({ func: cleanup, args: ["disclosure session"] });
  assert.equal(await disclosure.request(observed, ["observe"]), true);
  assert.equal(await headings.request(observed, ["verify"]), true);
  disclosure.close();
  assert.equal(headings.signal.aborted, false, "closing disclosure does not close headings");
  await assert.rejects(disclosure.request(observed), { name: "AbortError" });
  headings.close();
  headings.close();
  assert.deepEqual(calls.map(c => [c.target, c.func, c.args]), [
    [{ tabId: tab.id, documentIds: [doc] }, observed, ["observe"]],
    [{ tabId: tab.id, documentIds: [doc] }, observed, ["verify"]],
    [{ tabId: tab.id, documentIds: [doc] }, cleanup, ["disclosure session"]],
    [{ tabId: tab.id, documentIds: [doc] }, cleanup, ["heading session"]],
  ]);
});

test("no receipt or payload from a missing, multiple, foreign or mismatched frame is accepted", async () => {
  for (const reply of [[], [null], [{ frameId: 1, documentId: doc, result: true }],
    [{ frameId: 0, result: true }], [{ frameId: 0, documentId: doc }, undefined]]) {
    const f = fixture();
    f.reply(async () => reply);
    await assert.rejects(f.target.document().request(observed));
  }
  const f = fixture(), lease = f.target.document();
  await lease.request(observed);
  f.reply(async () => [{ frameId: 0, documentId: replacement, result: true }]);
  await assert.rejects(lease.request(observed));
  assert.equal(lease.documentId, doc);
  f.reply(async () => [{ frameId: 0, documentId: doc, result: "malformed" }]);
  await assert.rejects(lease.request(observed, [], { valid: result => result === true }));
  assert.ok(f.calls.slice(1).every(c => c.target.documentIds[0] === doc));
});

test("late initial injection is never consumed after Stop, and cleanup targets only its returned document", async () => {
  const f = fixture(), lease = f.target.document({ func: cleanup, args: ["old session"] });
  let release;
  f.reply(async request => request.func === observed ? new Promise(done => release = done) : []);
  const waiting = lease.request(observed);
  await assert.rejects(lease.request(observed), /binding unavailable/iu);
  lease.close();
  assert.equal(f.calls.length, 1, "cannot guess the document for cleanup");
  release([{ frameId: 0, documentId: doc, result: true }]);
  await assert.rejects(waiting, { name: "AbortError" });
  await tick();
  assert.deepEqual(f.calls[1], { target: { tabId: tab.id, documentIds: [doc] }, world: "ISOLATED",
    func: cleanup, args: ["old session"] });
  lease.close();
  await assert.rejects(lease.request(observed));
  assert.equal(f.calls.length, 2);
});

test("a one-shot window observation honours its external cancellation signal", async () => {
  const f = fixture(), lease = f.target.document(), abort = new AbortController();
  let release;
  f.reply(() => new Promise(done => release = done));
  const waiting = lease.request(observed, [], { signal: abort.signal });
  abort.abort();
  release([{ frameId: 0, documentId: doc, result: true }]);
  await assert.rejects(waiting, { name: "AbortError" });
});

test("watch's page port must originate from the bound active top document in its original tab", async () => {
  const lease = fixture().target.document();
  await lease.request(observed);
  const sender = { frameId: 0, documentId: doc, documentLifecycle: "active", url: tab.url, tab };
  assert.equal(lease.matchesSender(sender), true);
  for (const change of [{ frameId: 1 }, { documentId: replacement }, { documentLifecycle: "cached" },
    { tab: undefined }, { tab: { ...tab, windowId: 8 } }, { tab: { ...tab, id: 5 } },
    { tab: { ...tab, incognito: true } }, { tab: { ...tab, active: false } }, { url: tab.url + "#changed" }]) {
    assert.ok(!lease.matchesSender({ ...sender, ...change }));
  }
  lease.close();
  assert.equal(lease.matchesSender(sender), false);
});

function port(name, sender) {
  const out = [];
  return { name, sender, out, disconnected: false, onDisconnect: event(), onMessage: event(),
    postMessage: value => out.push(value), disconnect() {
      if (this.disconnected) return;
      this.disconnected = true;
      this.onDisconnect.emit();
    } };
}
async function waitFor(predicate) {
  const deadline = Date.now() + 1500;
  while (!predicate()) {
    assert.ok(Date.now() < deadline, "Expected fixture event did not arrive");
    await new Promise(resolve => setTimeout(resolve, 1));
  }
}

test("actual Media Hunter worker preserves authorization, one credit, bound sender and cancellation", async t => {
  const { calls, events, reply } = fixture();
  const origin = new URL(tab.url).origin;
  const extension = "a".repeat(32);
  const key = "c".repeat(32);
  const { createHash } = await import("node:crypto");
  const natives = [];
  const onConnect = event();
  chrome.runtime = { id: extension, onConnect, getURL: path => "chrome-extension://" + extension + "/" + path,
    connectNative(name) {
      const session = port(name);
      natives.push(session);
      return session;
    } };
  chrome.storage = { local: { async setAccessLevel() {}, async get() { return { studioWindowKey: key }; } }, onChanged: event() };
  chrome.windows = { async get() { return { type: "normal" }; } };
  reply(async request => [{ frameId: 0, documentId: doc,
    result: request.func.name === "inspectPngs" ? true : origin }]);
  await import("../browser/chrome/png-watch.js");
  const panel = port("png-watch-control", { id: extension, url: chrome.runtime.getURL("popup.html") });
  onConnect.emit(panel);
  const control = operation => panel.onMessage.emit({ operation, window: tab.windowId, tab: tab.id });
  t.after(() => control("stop"));
  control("start");
  await waitFor(() => natives[0]?.out.length);
  const native = natives[0];
  const claim = native.out[0];
  assert.deepEqual({ ...claim, session: "-", sampled: 0 }, {
    schema: "reflexcore.watch.v1", operation: "start", origin, token: createHash("sha256")
      .update(["rc-media-v1", key, extension, origin].join("|")).digest("hex"),
    session: "-", tab: tab.id, document: doc, sampled: 0,
  });
  assert.match(claim.session, /^[a-f0-9]{32}$/u);
  assert.equal(native.name, "com.reflexcore.chrome_local_page");
  native.onMessage.emit({ status: "ready", remaining: 2, min_width: 32 });
  await waitFor(() => calls.some(c => c.func.name === "inspectPngs"));
  assert.deepEqual(calls.map(c => c.target), [{ tabId: tab.id, frameIds: [0] }, { tabId: tab.id, documentIds: [doc] }]);
  assert.deepEqual(calls[1].args, ["watch", null, origin, 32, false, { min_height: 1, shape: "any", uhd: false }]);
  const sender = { id: extension, frameId: 0, documentId: doc, documentLifecycle: "active", url: tab.url, origin, tab };
  for (const change of [{ documentId: replacement }, { frameId: 1 }, { origin: "https://other.invalid" },
    { tab: { ...tab, windowId: tab.windowId + 1 } }, { url: tab.url + "#replaced" }]) {
    const foreign = port("png-watch-page", { ...sender, ...change });
    onConnect.emit(foreign);
    assert.equal(foreign.disconnected, true);
    assert.deepEqual(foreign.out, []);
  }
  const page = port("png-watch-page", sender);
  onConnect.emit(page);
  assert.deepEqual(page.out, ["next"]);
  // A watch remains associated with its original document after a transient
  // switch to another tab. The actual injected page still pauses when hidden.
  events.onActivated.emit({ tabId: 42, windowId: tab.windowId });
  assert.equal(native.disconnected, false);
  assert.equal(page.disconnected, false);
  const item = { width: 64, height: 32, url: origin + "/sample.png", sampled: Date.now() };
  page.onMessage.emit(item);
  await waitFor(() => native.out.length === 2);
  assert.deepEqual(native.out[1], { schema: "reflexcore.watch.v1", operation: "png",
    session: claim.session, tab: tab.id, document: doc, ...item });
  native.onMessage.emit({ status: "accepted", remaining: 1 });
  await tick();
  assert.deepEqual(page.out, ["next"], "accepted is not a new observation credit");
  native.onMessage.emit({ status: "next", remaining: 1 });
  await tick();
  assert.deepEqual(page.out, ["next", "next"]);
  events.onDetached.emit(tab.id, { oldWindowId: tab.windowId });
  assert.equal(page.disconnected, true);
  assert.equal(native.disconnected, true);
  assert.equal(panel.out.at(-1).message, "Stopped watching. Check Media Hunter for files already accepted.");

  let resume;
  reply(async () => new Promise(resolve => resume = resolve));
  control("start");
  await waitFor(() => typeof resume === "function");
  control("stop");
  resume([{ frameId: 0, documentId: replacement, result: origin }]);
  await tick();
  await tick();
  assert.equal(natives.length, 1, "late binding must not open another native session");
});

class Control extends EventTarget {
  value = "";
  disabled = false;
  hidden = true;
  checked = false;
  validity = { valid: true };
  children = [];
  get childElementCount() { return this.children.length; }
  replaceChildren(...children) { this.children = children; }
  append(...children) { this.children.push(...children); }
  querySelectorAll() { return this.children.map(node => node.children[0]).filter(Boolean); }
}

test("actual popup window and image review preserve signed fields and discard replaced or cancelled observation", async t => {
  const { target, calls, reply } = fixture();
  const controls = new Map();
  const control = id => {
    if (!controls.has(id)) controls.set(id, new Control());
    return controls.get(id);
  };
  globalThis.document = { getElementById: control, createElement: () => new Control() };
  globalThis.window = new Control();
  const extension = "a".repeat(32), key = "c".repeat(32), requestId = "d".repeat(32);
  const oldDoc = "a".repeat(32), newDoc = "b".repeat(32), origin = new URL(tab.url).origin;
  const item = { width: 64, height: 32, url: origin + "/sample.png" };
  const inventories = { total: 3, pinned: 1, audible: 0, discarded: 1, grouped: 2 };
  const { createHash, createHmac } = await import("node:crypto");
  const schema = "reflexcore.browser.v1";
  const channel = createHash("sha256").update(schema + "|" + key).digest("hex").slice(0, 32);
  const connections = [];
  let selecting = false;
  chrome.runtime = {
    id: extension,
    connect: () => port("png-watch-control"),
    async sendMessage(request) {
      assert.deepEqual(request, { operation: "window-counts", window: tab.windowId, tab: tab.id });
      return inventories;
    },
    connectNative(name) {
      const session = port(name);
      const isSelection = selecting;
      assert.equal(name, "com.reflexcore.chrome_local_page");
      connections.push(session);
      let challenge;
      const sign = (role, fields = []) => createHmac("sha256", key)
        .update([role, channel, challenge, extension, requestId, ...fields].join("|")).digest("hex");
      session.postMessage = packet => {
        session.out.push(packet);
        if (packet.operation === "connect") {
          challenge = packet.challenge;
          assert.match(challenge, /^[a-f0-9]{32}$/u);
          assert.deepEqual(packet, { schema, operation: "connect", channel, challenge, extension });
          queueMicrotask(() => session.onMessage.emit({ schema, request: requestId,
            proof: sign(isSelection ? "select-png" : "studio") }));
        } else {
          const { schema: actual, operation, request, proof, ...fields } = packet;
          assert.equal(actual, schema);
          assert.equal(operation, isSelection ? "select_png" : "observe");
          assert.equal(request, requestId);
          assert.equal(proof, sign(operation, Object.values(fields)));
          queueMicrotask(() => session.onMessage.emit({ schema, request: requestId, accepted: true,
            proof: sign(isSelection ? "selected" : "accepted") }));
        }
      };
      return session;
    },
  };
  chrome.storage = { local: { async setAccessLevel() {}, async get() { return { studioWindowKey: key }; },
    async set() { assert.fail("Known pairing key should not be rewritten"); } }, onChanged: event() };
  reply(async request => [{ frameId: 0, documentId: oldDoc,
    result: request.func.name === "measureMedia" ? { images: 1, videos: 0, width: 64, height: 32, partial: 0 } : null }]);
  const { enableWindowCheck } = await import("../browser/chrome/window-check.js");
  enableWindowCheck(target);
  const click = id => control(id).dispatchEvent(new Event("click"));
  const submit = () => control("browser-form").dispatchEvent(new Event("submit", { cancelable: true }));
  t.after(() => click("stop"));
  await waitFor(() => control("browser-status").textContent === "Paired. Waiting for your approval.");
  control("browser-media").checked = true;
  submit();
  await waitFor(() => control("browser-status").textContent === "Window summary verified by Studio.");
  assert.equal(connections[0].disconnected, true);
  assert.deepEqual({ ...connections[0].out[1], sampled: 0, proof: "-" }, {
    schema, operation: "observe", request: requestId, window: tab.windowId, tab: tab.id,
    ...inventories, images: 1, videos: 0, width: 64, height: 32, partial: 0, document: oldDoc,
    sampled: 0, proof: "-",
  });
  assert.deepEqual(calls[0].target, { tabId: tab.id, frameIds: [0] });

  let release;
  reply(async () => new Promise(resolve => release = resolve));
  control("browser-media").checked = true;
  submit();
  await waitFor(() => typeof release === "function");
  click("browser-cancel");
  await waitFor(() => control("browser-status").textContent === "Check cancelled or expired. No confirmation.");
  release([{ frameId: 0, documentId: oldDoc, result: { images: 1, videos: 0, width: 64, height: 32, partial: 0 } }]);
  await tick();
  await tick();
  assert.equal(connections[1].out.length, 1, "late media summary must not be sent");

  // A cancelled review scan cannot replace its later review or clean up that
  // review's session. Let the original scan resolve after a new scan succeeds.
  let previous, activeSession;
  reply(async request => {
    const [action, session] = request.args;
    if (action === "close") return [{ frameId: 0, documentId: request.target.documentIds[0], result: null }];
    if (action === "scan" && !previous) {
      previous = session;
      return new Promise(resolve => release = resolve);
    }
    activeSession ??= session;
    assert.equal(activeSession, session);
    return [{ frameId: 0, documentId: newDoc,
      result: action === "scan" ? { items: [item], partial: false, unavailable: false } : item }];
  });
  control("png-shape").value = control("png-format").value = "any";
  click("png-scan");
  await waitFor(() => Boolean(previous));
  click("png-cancel");
  click("png-scan");
  await waitFor(() => control("png-status").textContent === "Choose an image to send for review.");
  release([{ frameId: 0, documentId: oldDoc, result: { items: [item], partial: false, unavailable: false } }]);
  await tick();
  assert.equal(control("png-status").textContent, "Choose an image to send for review.");
  assert.equal(activeSession === previous, false);
  assert.ok(calls.some(c => c.args?.[0] === "close" && c.args[1] === previous &&
    c.target.documentIds[0] === oldDoc), "late review cleanup must use only the retired document");
  const radio = control("png-results").querySelectorAll()[0];
  radio.checked = true;
  radio.dispatchEvent(new Event("change"));
  selecting = true;
  click("png-send");
  await waitFor(() => control("png-status").textContent === "Studio received the selection for review.");
  assert.deepEqual({ ...connections[2].out[1], sampled: 0, proof: "-" }, {
    schema, operation: "select_png", request: requestId, window: tab.windowId, tab: tab.id,
    document: newDoc, ...item, sampled: 0, proof: "-",
  });
  const verified = calls.filter(c => c.args?.[0] === "verify");
  assert.equal(verified.length, 2);
  assert.ok(verified.every(c => c.target.documentIds[0] === newDoc && c.args[1] === activeSession));
  assert.equal(connections[2].disconnected, true);
});

test("moving an observed popup tab to a new window retires headings as well as window/review controls", async t => {
  const { calls, events, reply, replaceTab } = fixture();
  const controls = new Map();
  const control = id => {
    if (!controls.has(id)) controls.set(id, new Control());
    return controls.get(id);
  };
  globalThis.document = { getElementById: control, createElement: () => new Control() };
  globalThis.window = new Control();
  chrome.extension = { getViews: () => [window] };
  chrome.tabs.query = async () => [tab];
  chrome.runtime = { connect: () => port("png-watch-control") };
  chrome.storage = { local: { async setAccessLevel() {}, async get() { return {}; } }, onChanged: event() };
  reply(async request => [{ frameId: 0, documentId: doc,
    result: request.args[0].operation === "observe" ?
      { headings: ["Fixture heading"], links: [], complete: true, exactHeadings: true } : true }]);
  await import("../browser/chrome/popup.js");
  t.after(() => control("stop").dispatchEvent(new Event("click")));
  await waitFor(() => control("results").hidden === false);
  const oldButton = control("headings").children[0].children[0];
  const saved = calls.length;
  replaceTab({ windowId: tab.windowId + 1 });
  events.onDetached.emit(tab.id, { oldWindowId: tab.windowId });
  // Browser-check used to end independently while the heading controls
  // remained usable on the moved tab. Both should retire immediately.
  assert.equal(control("browser-form").hidden, true);
  assert.equal(control("results").hidden, true);
  assert.deepEqual(calls.slice(saved).map(c => [c.args[0].operation, c.target]), [
    ["stop", { tabId: tab.id, documentIds: [doc] }],
  ]);
  oldButton.dispatchEvent(new Event("click"));
  await tick();
  assert.equal(calls.length, saved + 1);
});

test("every JavaScript module reachable by the two Chrome entry points ships in all checked inventories", async () => {
  const { readFile } = await import("node:fs/promises");
  const source = file => readFile(new URL("../" + file, import.meta.url), "utf8");
  const manifest = JSON.parse(await source("browser/chrome/manifest.json"));
  const popup = await source("browser/chrome/" + manifest.action.default_popup);
  const roots = [manifest.background.service_worker, ...Array.from(popup.matchAll(/<script[^>]+src="([^"]+\.js)"/gu), m => m[1])];
  assert.ok(roots.includes("popup.js"));
  const visited = new Set();
  while (roots.length) {
    const file = roots.pop();
    if (visited.has(file)) continue;
    visited.add(file);
    const code = await source("browser/chrome/" + file);
    for (const [, dependency] of code.matchAll(/^import .*?['"]\.\/([^'"]+\.js)['"];/gmu)) {
      roots.push(dependency);
    }
    // Side-effect imports (the watch entry point).
    for (const [, dependency] of code.matchAll(/^import ['"]\.\/([^'"]+\.js)['"];/gmu)) {
      roots.push(dependency);
    }
  }
  assert.ok(visited.has("tab-document.js"));
  for (const file of ["ui/ChromeHost.cs", "packaging/Build-WindowsRelease.ps1", "tasks/Test-ChromeLocalPage.mjs"]) {
    const code = await source(file);
    for (const module of visited) {
      // The packager gets its entry worker from the manifest, rather than a literal.
      if (file.endsWith(".ps1") && module === manifest.background.service_worker &&
          code.includes("$manifest.background.service_worker")) continue;
      assert.ok(code.includes('"' + module + '"') || code.includes("'" + module + "'"), file + " omitted " + module);
    }
  }
});
