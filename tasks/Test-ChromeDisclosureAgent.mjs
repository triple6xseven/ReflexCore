// Real extension entry: REFLEXCORE_CHROME_EXECUTABLE=/path/to/chrome node tasks/Test-ChromeDisclosureAgent.mjs [--seed=123]
// Optional, *not browser evidence*: install jsdom 27 in a test prefix, then set NODE_PATH=<prefix>/node_modules and add --dom.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { mkdtemp, rm, readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { disclosureRequest } from "../browser/chrome/disclosure-document.js";
import { runDisclosureDiscovery, runDisclosureGoal } from "../browser/chrome/disclosure-policy.js";

const args = process.argv.slice(2);
assert.ok(args.every(a => a === "--dom" || /^--seed=\d{1,9}$/u.test(a)), "Use --dom and/or --seed=<integer>");
const dom = args.includes("--dom");
const seed = Number(args.find(a => a.startsWith("--seed="))?.slice(7) ?? 17041);
const extensionPath = fileURLToPath(new URL("../browser/chrome/", import.meta.url));
const scenarios = [...Array(8).fill("opened"), "already_open", "ambiguous", "absent", "incomplete"];
const summary = { seed, mode: dom ? "simulated DOM + actual adapter/policy (no toolbar)" : "real Chrome toolbar", results: [] };
const receipts = {
  opened: "Opened the section and verified its state.", already_open: "The section was already open; its state was verified.",
  ambiguous: "More than one section has that label. Nothing changed.", absent: "No available section has that label.",
  incomplete: "The page scan was incomplete. Nothing changed.",
};
function fixture(i, kind) {
  let n = (seed + i * 1779033703) >>> 0;
  const rand = () => ((n = (Math.imul(n, 1664525) + 1013904223) >>> 0) / 4294967296);
  const nonce = () => Math.floor(rand() * 0x7fffffff).toString(36);
  const label = "Map " + nonce() + " " + nonce();
  const target = nonce();
  function section(text, key = nonce(), attrs = "") {
    const wrap = rand() > .5 ? "section" : "article";
    return '<' + wrap + '><details id="' + key + '" ' + attrs + '><summary><span>' + text +
      '</span></summary>Local note</details></' + wrap + '>';
  }
  const visible = [section(label + " archived"), section("Draft " + label), section("Notes " + nonce(), nonce(), "open")];
  if (kind !== "absent") visible.push(section(label, target, kind === "already_open" ? "open" : ""));
  if (kind === "ambiguous") visible.push(section(label));
  for (let k = visible.length - 1; k > 0; --k) {
    const j = Math.floor(rand() * (k + 1)); [visible[k], visible[j]] = [visible[j], visible[k]];
  }
  const html = '<!doctype html><meta charset=utf-8><title>Map</title><h1>Local map</h1>' +
    '<div hidden>' + section(label) + '</div><button>' + label + '</button>' +
    (kind === "absent" ? section(label, "disabled-match", 'aria-disabled="true"') : '') +
    (kind === "incomplete" ? '<i></i>'.repeat(1210) : '') + visible.join('');
  return { html, goal: label, target };
}
function pathFixture(ambiguous = false) {
  const section = "Atlas " + seed.toString(36);
  const child = "Dispatch " + (seed ^ 1779033703).toString(36);
  const grandchild = "Permit " + (seed ^ 1013904223).toString(36);
  return {
    goal: section, child, grandchild,
    expectedWrites: ambiguous ? ["main-atlas"] : ["main-atlas", "dispatch", "permit"],
    html: '<!doctype html><meta charset=utf-8><title>Local path</title><h1>Local map</h1>' +
      '<details id="decoy-atlas" open><summary>Unrelated atlas</summary>' +
      '<details id="decoy-dispatch"><summary>' + child + '</summary>Not the selected path</details>' +
      '<details id="decoy-permit"><summary>' + grandchild + '</summary>Another section</details></details>' +
      '<article><details id="main-atlas"><summary><span>' + section + '</span></summary>' +
      '<section><details id="dispatch"><summary>' + child + '</summary>' +
      '<div><details id="permit"><summary>' + grandchild + '</summary>Local note</details></div>' +
      '</details></section>' + (ambiguous ? '<details id="same-parent-duplicate"><summary>' + child +
        '</summary>Ambiguous under the chosen parent</details>' : '') + '</details></article>',
  };
}
const discoverKinds = ["opened_discovery", "ambiguous_discovery", "partial_discovery", "no_branch_discovery"];
const discoveryAmbiguous = "Stopped: more than one section could match or continue the search.";
function discoveryFixture(kind) {
  const subject = ["Aurora", "Juniper", "Cormorant", "Granite"][seed % 4];
  const goal = "Permit " + subject + " " + seed.toString(36);
  const target = "chosen-permit";
  const details = (id, label, content, open = false) => '<details id="' + id + '"' +
    (open ? " open" : "") + "><summary><span>" + label + "</span></summary>" + content + "</details>";
  const leaf = details(target, goal, "<p>Expected owned note</p>");
  const child = details("chosen-desk", subject + " intake desk", "<article>" + leaf + "</article>");
  // This remains a fallback fixture: neither visible scope already offers the exact goal.
  const outside = details("outside-register", "Unrelated register",
    details("outside-permit", goal + " facsimile", "<p>Near match in a different branch</p>"), true);
  const innerDecoy = details("alternate-desk", subject + " review desk",
    details("alternate-permit", goal, "<p>Another equally plausible branch</p>"));
  const outerDecoy = details("alternate-depot", subject + " upland depot",
    details("alternate-outer-permit", goal, "<p>Another equally plausible root</p>"));
  const innerNoise = details("unrelated-desk", "Archive catalogue",
    details("unrelated-index", "Manifest", "<p>Unrelated child</p>"));
  const primary = details("chosen-depot", subject + " coastal depot",
    "<section>" + innerNoise + child + (kind === "partial_discovery" ? innerDecoy : "") + "</section>");
  const roots = kind === "no_branch_discovery"
    ? [details("nonbranch", subject + " status record", "<p>No native child controls</p>")]
    : [outside, primary, details("noise-shelf", "Inventory ledger", "<p>Distractor</p>")];
  if (kind === "ambiguous_discovery") roots.push(outerDecoy);
  const ordered = roots.slice(seed % roots.length).concat(roots.slice(0, seed % roots.length));
  return {
    kind, goal, target, discovery: true,
    expectedWrites: kind === "opened_discovery" ? ["chosen-depot", "chosen-desk", target] :
      kind === "partial_discovery" ? ["chosen-depot"] : [],
    html: "<!doctype html><meta charset=utf-8><title>Goal-only fixture</title><h1>Regional directory</h1>" +
      ordered.map((root, i) => i % 2 ? "<article>" + root + "</article>" : "<section>" + root + "</section>").join(""),
  };
}
const visibleExactKinds = ["visible_exact", "visible_exact_already_open", "visible_exact_ambiguous"];
function visibleExactFixture(kind) {
  const subject = ["Talus", "Jardín", "Cèdre", "Archives"][seed % 4];
  const goal = "Request " + subject + " " + seed.toString(36);
  const target = "visible-selected";
  const duplicate = kind === "visible_exact_ambiguous";
  const alreadyOpen = kind === "visible_exact_already_open";
  const details = (id, label, content, open = false) => '<details id="' + id + '"' +
    (open ? " open" : "") + "><summary><span>" + label + "</span></summary>" + content + "</details>";
  // Both top-level branches have the same strong topical clue and are already
  // open. Their order does not encode the goal: the genuine target is in the
  // second branch, behind one more already-open scope.
  const first = details("visible-first-root", subject + " east office",
    details("visible-first-result", duplicate ? goal : goal + " draft", "<p>Other record</p>"), true);
  const second = details("visible-second-root", subject + " west office",
    "<article>" + details("visible-nested-room", "Desk inventory",
      details(target, goal, "<p>Expected owned note</p>", alreadyOpen), true) + "</article>", true);
  return {
    kind, goal, target, discovery: true,
    expectedWrites: duplicate || alreadyOpen ? [] : [target],
    expectedOutcome: { status: duplicate ? "ambiguous" : alreadyOpen ? "already_open" : "opened",
      verified: duplicate ? 0 : 1, targetVerified: !duplicate },
    expectedReceipt: duplicate ? discoveryAmbiguous :
      "Found and verified the requested section." + (alreadyOpen ? " It was already open." : ""),
    expectedOperations: ["begin", "locate-visible", ...(duplicate ? [] :
      [...(alreadyOpen ? [] : ["open-visible"]), "verify-visible"])],
    html: "<!doctype html><meta charset=utf-8><title>Visible scopes</title><h1>Local directory</h1>" +
      "<section>" + first + "</section><div>" + second + "</div>",
  };
}

// Real-toolbar holdout, deliberately not included in the simulated suite:
// Normalize a copied label and open only the eligible leaf under already-open parents.
function discoveryHoldoutFixture() {
  const subject = ["Café", "Cèdre", "Érable"][seed % 3];
  const label = subject + " historique " + seed.toString(36);
  const target = "held-leaf";
  const details = (id, name, body, open = false) => '<details id="' + id + '"' +
    (open ? " open" : "") + "><summary>" + name + "</summary>" + body + "</details>";
  const chosen = details("held-root", subject + " registre",
    "<article>" + details("held-stage", subject + " archives",
      "<div>" + details(target, "<span>" + label + "</span>", "<p>Expected leaf</p>") + "</div>", true) +
    "</article>" + details("held-near-leaf", subject + " archives abrégées", "<p>Leaf only</p>"), true);
  const detour = details("held-detour", "Bibliothèque",
    details("held-detour-leaf", "Index général", "<p>No matching label</p>"));
  const roots = seed % 2 ? detour + chosen : chosen + detour;
  return { kind: "holdout_discovery", discovery: true, goal: label.normalize("NFD").toUpperCase(),
    expectedWrites: [target], html: "<!doctype html><meta charset=utf-8><title>History</title><h1>Local archive</h1>" + roots };
}
// These observers are test-only. Oracle keys are not arguments to any production function.
const readState = () => Object.fromEntries([...document.querySelectorAll("details")].map(d => [d.id, d.open]));
const installWitness = () => {
  globalThis.testChanges = [];
  globalThis.testTouches = 0;
  for (const type of ["click", "submit"]) document.addEventListener(type, () => { ++globalThis.testTouches; }, true);
  new MutationObserver(list => { for (const m of list) globalThis.testChanges.push(m.target.id); })
    .observe(document.documentElement, { attributes: true, attributeFilter: ["open"], subtree: true });
};
function verify(before, after, seen, touches, expectedWrites) {
  assert.deepEqual(after, { ...before, ...Object.fromEntries(expectedWrites.map(id => [id, true])) }, "wrong final DOM");
  assert.deepEqual(seen, expectedWrites, "unexpected detail mutation");
  assert.equal(touches, 0, "agent clicked or submitted in the document");
}

async function simulated() {
  const { JSDOM } = createRequire(import.meta.url)("jsdom");
  const fixtures = [...scenarios, "stale", "disabled"].map((kind, i) => ({ kind, ...fixture(i, kind) }));
  fixtures.push(...discoverKinds.map(discoveryFixture), ...visibleExactKinds.map(visibleExactFixture));
  fixtures.push({
    ...visibleExactFixture("visible_exact_ambiguous"),
    kind: "visible_unreadable_open_scope",
    expectedOutcome: { status: "incomplete", verified: 0, targetVerified: false },
    expectedOperations: ["begin", "locate-visible"],
  });
  fixtures.push({
    kind: "stale_visible_absence", discovery: true, goal: "Shipping Label", expectedWrites: [],
    html: '<!doctype html><details open><summary>Shipping workspace</summary>' +
      '<details id="stale-first"><summary>Draft</summary></details></details>' +
      '<details open><summary>Archive collection</summary>' +
      '<details id="stale-second"><summary>Old entry</summary></details></details>',
  });
  for (const [i, { kind, html, goal, target, discovery, expectedWrites, expectedOutcome, expectedOperations }]
    of fixtures.entries()) {
    const page = new JSDOM(html, { url: "http://127.0.0.1/test", runScripts: "outside-only", pretendToBeVisual: true });
    const w = page.window;
    try {
      if (kind === "visible_unreadable_open_scope") {
        w.document.querySelector("#visible-first-root > summary").textContent = "x".repeat(121);
      }
      // jsdom has no layout engine. These fixtures need only hidden and closed disclosures.
      w.Element.prototype.checkVisibility = function () {
        if (this.closest("[hidden]")) return false;
        for (let parent = this.parentElement; parent; parent = parent.parentElement) {
          if (parent.matches("details:not([open])") &&
              !(parent.firstElementChild?.matches("summary") && parent.firstElementChild.contains(this))) return false;
        }
        return true;
      };
      w.Element.prototype.getClientRects = function () { return this.checkVisibility() ? [{}] : []; };
      if (!w.crypto.randomUUID) Object.defineProperty(w.crypto, "randomUUID", { value: () => crypto.randomUUID() });
      const invoke = w.eval("(" + disclosureRequest.toString() + ")");
      const state = w.eval("(" + readState.toString() + ")");
      w.eval("(" + installWitness.toString() + ")()");
      const before = state(), session = "owned-run";
      const run = discovery ? runDisclosureDiscovery : runDisclosureGoal;
      const operations = [];
      const outcome = await run({ goal, request: async (operation, id, operationGoal) => {
        operations.push(operation);
        if (kind === "stale" && operation === "open") {
          const old = w.document.getElementById(target);
          old.replaceWith(old.cloneNode(true));
        }
        if (kind === "disabled" && operation === "open") {
          w.document.getElementById(target).parentElement.setAttribute("aria-disabled", "TRUE");
        }
        const reply = invoke({ operation, id, url: w.location.href, session,
          ...(operationGoal === undefined ? {} : { goal: operationGoal }),
          ...(discovery ? { pathMode: true, discoveryMode: true } : {}) });
        if (kind === "stale_visible_absence" && operation === "locate-visible") {
          assert.equal(reply.status, "absent");
          for (const id of ["stale-first", "stale-second"]) {
            w.document.querySelector("#" + id + " > summary").textContent = goal;
          }
        }
        return reply;
      } });
      if (kind === "stale_visible_absence") {
        assert.ok(["incomplete", "unconfirmed"].includes(outcome.status));
        assert.equal(outcome.targetVerified, false);
      } else if (expectedOutcome) {
        assert.deepEqual(outcome, expectedOutcome);
        assert.deepEqual(operations, expectedOperations);
      } else if (discovery) {
        const success = kind === "opened_discovery";
        assert.deepEqual(outcome, { status: success ? "opened" :
          kind === "no_branch_discovery" ? "not_found" : "ambiguous",
          verified: success ? 3 : kind === "partial_discovery" ? 1 : 0, targetVerified: success });
      } else {
        assert.equal(outcome.status, ({ absent: "not_found", stale: "unconfirmed", disabled: "unconfirmed" })[kind] ?? kind);
      }
      await Promise.resolve();
      verify({ ...before }, { ...state() }, Array.from(w.testChanges), w.testTouches,
        expectedWrites ?? (kind === "opened" ? [target] : []));
      summary.results.push({ i, kind, status: outcome.status });
    } finally { w.close(); }
  }
}

async function until(read, reason) {
  const end = Date.now() + 8000;
  while (Date.now() < end) { const result = await read(); if (result) return result; await sleep(30); }
  throw Error("Did not observe " + reason);
}
function connect(child) {
  const pending = new Map(); let seq = 0, input = "";
  let closed;
  function lost(error) {
    closed = error.message || "Chrome pipe closed";
    for (const complete of pending.values()) complete({ error: { message: closed } });
    pending.clear();
  }
  child.stdio[3].on("error", lost);
  child.stdio[4].on("error", lost).on("end", () => lost(Error("Chrome pipe closed")));
  child.stdio[4].setEncoding("utf8").on("data", chunk => {
    input += chunk;
    for (let end; (end = input.indexOf("\0")) !== -1;) {
      const msg = JSON.parse(input.slice(0, end)); input = input.slice(end + 1);
      const waiter = pending.get(msg.id);
      if (waiter) { pending.delete(msg.id); waiter(msg); }
    }
  });
  return (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    if (closed) { reject(Error(closed)); return; }
    const id = ++seq;
    const timeout = setTimeout(() => { pending.delete(id); reject(Error(method + " timed out")); }, 6000);
    pending.set(id, msg => {
      clearTimeout(timeout);
      if (msg.error) reject(Error(method + ": " + msg.error.message)); else resolve(msg.result);
    });
    child.stdio[3].write(JSON.stringify({ id, method, params, sessionId }) + "\0", err => {
      if (err) { clearTimeout(timeout); pending.delete(id); reject(err); }
    });
  });
}
async function retireBrowser(child, send) {
  if (!child?.pid || child.exitCode !== null || child.signalCode !== null) return;
  const exited = once(child, "exit").then(() => true, () => false);
  const wait = ms => Promise.race([exited, sleep(ms, false, { ref: false })]);
  if (send) {
    // Pipe closure can race the Browser.close reply; the exit, not the reply, is decisive.
    void send("Browser.close").catch(() => {});
    if (await wait(2500)) return;
  }
  child.kill();
  if (await wait(1500)) return;
  child.kill("SIGKILL");
  if (await wait(1500)) return;
  for (const stream of child.stdio) stream?.destroy();
  child.unref();
  throw Error("The owned Chrome process could not be retired; leaving its isolated profile untouched");
}

async function browserRun() {
  const binary = process.env.REFLEXCORE_CHROME_EXECUTABLE;
  assert.ok(binary, "Set REFLEXCORE_CHROME_EXECUTABLE to a modern full Chrome for Testing executable");
  const fixtures = [...scenarios.map((kind, i) => ({ kind, ...fixture(i, kind) })),
    { kind: "opened_path", ...pathFixture() }, { kind: "partial_path", ...pathFixture(true) },
    ...discoverKinds.map(discoveryFixture), ...visibleExactKinds.map(visibleExactFixture), discoveryHoldoutFixture()];
  const server = createServer((req, res) => {
    const i = /^\/case-(\d+)$/u.exec(req.url)?.[1];
    if (i === undefined || !fixtures[i]) { res.writeHead(404); res.end(); return; }
    res.writeHead(200, { "Content-Type": "text/html;charset=utf-8", "Cache-Control": "no-store",
      "Content-Security-Policy": "default-src 'none'; form-action 'none'; base-uri 'none'" });
    res.end(fixtures[i].html);
  });
  const dir = await mkdtemp(join(tmpdir(), "reflex-disclosure-"));
  let child, send, runError;
  try {
    server.listen(0, "127.0.0.1"); await once(server, "listening");
    const origin = "http://127.0.0.1:" + server.address().port;
    child = spawn(binary, ["--headless", "--no-first-run", "--disable-background-networking", "--disable-component-update",
      "--disable-dev-shm-usage", "--no-proxy-server", "--remote-debugging-pipe", "--enable-unsafe-extension-debugging",
      "--user-data-dir=" + dir, "about:blank"], { env: { ...process.env, ...(process.platform === "linux" ? {
        HOME: dir, XDG_CONFIG_HOME: join(dir, "config"), XDG_CACHE_HOME: join(dir, "cache"),
      } : {}) }, stdio: ["ignore", "ignore", "inherit", "pipe", "pipe"] });
    await once(child, "spawn");
    send = connect(child);
    summary.browser = (await send("Browser.getVersion")).product;
    const { id } = await send("Extensions.loadUnpacked", { path: extensionPath });
    const { key } = JSON.parse(await readFile(join(extensionPath, "manifest.json"), "utf8"));
    assert.equal(id, createHash("sha256").update(Buffer.from(key, "base64")).digest("hex").slice(0,32)
      .replace(/./g, c => String.fromCharCode(97+parseInt(c,16))));
    const targets = async () => (await send("Target.getTargets", { filter: [{ exclude: false }] })).targetInfos;
    async function attach(targetId) {
      const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
      return async expression => {
        const out = await send("Runtime.evaluate", { expression, returnByValue: true }, sessionId);
        assert.ok(!out.exceptionDetails, out.exceptionDetails?.exception?.description);
        return out.result.value;
      };
    }
    const popupUrl = "chrome-extension://" + id + "/popup.html";
    // Reaching the popup URL as a regular tab must not stand in for the toolbar grant.
    const { targetId: unboundId } = await send("Target.createTarget", { url: popupUrl });
    const evalUnbound = await attach(unboundId);
    await until(() => evalUnbound("document.querySelector('#status')?.textContent === " +
      "'Open ReflexCore Local Page from the Chrome toolbar.'"), "refusal on unbound popup tab");
    assert.equal(await evalUnbound("document.querySelector('#results').hidden && " +
      "document.querySelector('#disclosure-run').disabled"), true);
    await send("Target.closeTarget", { targetId: unboundId });
    await until(async () => !(await targets()).some(t => t.url === popupUrl), "unbound popup tab closure");
    summary.unboundPopupRefused = true;

    for (const [i, { kind, goal, child, grandchild, target, discovery, expectedWrites, expectedReceipt }]
      of fixtures.entries()) {
      const url = origin + "/case-" + i;
      const { targetId } = await send("Target.createTarget", { url });
      const evalPage = await attach(targetId);
      await until(() => evalPage("location.href === " + JSON.stringify(url) + " && document.readyState==='complete'"), "owned page");
      await evalPage("(" + installWitness.toString() + ")()");
      const get = () => evalPage("(" + readState.toString() + ")()");
      const before = await get();
      await send("Target.activateTarget", { targetId });
      const tab = await until(async () => (await targets()).find(t => t.type === "tab" && t.url === url), "active tab");
      await send("Extensions.triggerAction", { id, targetId: tab.targetId });
      const popup = await until(async () => (await targets()).find(t => t.url === popupUrl), "popup");
      const evalPopup = await attach(popup.targetId);
      await until(() => evalPopup("document.querySelector('#disclosure-goal')?.offsetWidth > 0 && !document.querySelector('#disclosure-run').disabled"), "ready controls");
      if (kind === "opened_path" || kind === "partial_path") {
        await evalPopup(`const mode = document.querySelector('#disclosure-mode'); mode.value = 'nested';
          mode.dispatchEvent(new Event('change'));
          document.querySelector('#disclosure-child').value = ${JSON.stringify(child)};
          document.querySelector('#disclosure-grandchild').value = ${JSON.stringify(grandchild)};`);
        assert.equal(await evalPopup("document.querySelector('#disclosure-grandchild').offsetWidth > 0"), true);
      } else if (discovery) {
        await evalPopup(`const mode = document.querySelector('#disclosure-mode'); mode.value = 'discovery';
          mode.dispatchEvent(new Event('change'));`);
        assert.equal(await evalPopup("document.querySelector('#disclosure-mode').value === 'discovery' && " +
          "document.querySelector('#disclosure-child').disabled && document.querySelector('#disclosure-grandchild').disabled"), true);
      }
      await evalPopup("document.querySelector('#disclosure-goal').value = " + JSON.stringify(goal));
      await evalPopup("document.querySelector('#disclosure-run').click()");
      const status = await until(async () => {
        const msg = await evalPopup("document.querySelector('#disclosure-status').textContent");
        return msg && !msg.includes("…") && msg;
      }, "completion receipt");
      const expectedStatus = expectedReceipt ?? (kind === "opened_path" ? "Verified all 3 sections in the path." :
        kind === "partial_path" ? "Verified 1 of 3 sections. More than one section has the next label. " +
          "Sections may have opened; no changes were undone." :
        (kind === "opened_discovery" || kind === "holdout_discovery") ? "Found and verified the requested section." :
        kind === "ambiguous_discovery" ? discoveryAmbiguous :
        kind === "partial_discovery" ? discoveryAmbiguous +
          " Verified 1 section on the way. Sections may have opened; no changes were undone." :
        kind === "no_branch_discovery" ? "No available section has that label within the search limit." : receipts[kind]);
      assert.equal(status, expectedStatus, "case " + i + " (" + kind + ")");
      verify(before, await get(), await evalPage("testChanges"), await evalPage("testTouches"),
        expectedWrites ?? (kind === "opened" ? [target] : []));
      summary.results.push({ i, kind, status });
      await send("Target.closeTarget", { targetId: popup.targetId });
      await until(async () => !(await targets()).some(t => t.url === popupUrl), "toolbar popup closure");
      await send("Target.closeTarget", { targetId });
    }
  } catch (error) {
    runError = error;
    throw error;
  } finally {
    server.closeAllConnections(); server.close();
    try {
      await retireBrowser(child, send);
      await rm(dir, { recursive: true, force: true, maxRetries: 3, retryDelay: 100 });
    } catch (error) {
      if (!runError) throw error;
      console.error("Chrome test cleanup:", error.message);
    }
  }
}
try {
  if (dom) await simulated(); else await browserRun();
  console.log(JSON.stringify({ ...summary, verifiedOpen: summary.results.filter(r => r.kind === "opened").length,
    verifiedOpenPaths: summary.results.filter(r => r.kind === "opened_path").length,
    verifiedPartialPaths: summary.results.filter(r => r.kind === "partial_path").length,
    verifiedDiscoveries: summary.results.filter(r => r.kind === "opened_discovery").length,
    verifiedPartialDiscoveries: summary.results.filter(r => r.kind === "partial_discovery").length,
    verifiedDiscoveryRefusals: summary.results.filter(r => r.kind === "ambiguous_discovery").length,
    verifiedNoBranchDiscoveries: summary.results.filter(r => r.kind === "no_branch_discovery").length,
    verifiedVisibleExact: summary.results.filter(r => r.kind === "visible_exact").length,
    verifiedVisibleExactAlreadyOpen: summary.results.filter(r => r.kind === "visible_exact_already_open").length,
    verifiedVisibleExactDuplicateRefusals: summary.results.filter(r => r.kind === "visible_exact_ambiguous").length,
    ...(dom ? {} : { verifiedBrowserHoldouts: summary.results.filter(r => r.kind === "holdout_discovery").length }),
    verifiedNoMutation: summary.results.filter(r =>
      !["opened", "opened_path", "partial_path", "holdout_discovery", ...discoverKinds, ...visibleExactKinds].includes(r.kind)).length }, null, 2));
} catch (error) {
  console.error(JSON.stringify({ ...summary, error: error.message })); process.exitCode = 1;
}
