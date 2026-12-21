// node --version: 24+; install jsdom 27 in a test prefix and set NODE_PATH=<prefix>/node_modules.
// Run: node tasks/Test-ChromeDisclosurePath.mjs [--seed=17041]
// Simulated DOM with actual adapter/policy; no claim about Chrome toolbar or rendered layout.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { disclosureRequest } from "../browser/chrome/disclosure-document.js";
import { runDisclosurePath } from "../browser/chrome/disclosure-policy.js";

const args = process.argv.slice(2);
assert.ok(args.length <= 1 && args.every(a => /^--seed=\d{1,9}$/u.test(a)), "Use --seed=<integer>");
const seed = Number(args[0]?.slice(7) ?? 17041);
const { JSDOM } = createRequire(import.meta.url)("jsdom");

function fixture(seed, { depth = 2, allOpen = false, duplicateInside = false, absent = false } = {}) {
  let n = seed >>> 0;
  const rand = () => (n = (Math.imul(n, 1664525) + 1013904223) >>> 0);
  const key = () => rand().toString(36);
  const labels = Array.from({ length: depth }, (_, i) => ["Atlas", "Index", "Delivery"][i] + " " + key());
  const ids = labels.map(key);
  function details(label, children = "", id = key(), open = false) {
    return '<details id="' + id + '"' + (open ? " open" : "") + '><summary><span>' +
      label + "</span></summary>" + children + "</details>";
  }
  function wrapped(children) {
    const tag = ["section", "article", "div"][rand() % 3];
    return "<" + tag + ">" + children + "</" + tag + ">";
  }
  function shuffle(items) {
    for (let i = items.length - 1; i > 0; --i) {
      const j = rand() % (i + 1);
      [items[i], items[j]] = [items[j], items[i]];
    }
    return items.join("");
  }
  function branch(index) {
    const children = index + 1 < depth
      ? [wrapped(absent && index + 2 === depth ? "" : branch(index + 1)), details("Notes " + key())]
      : ["<p>Newly visible local note</p>"];
    if (duplicateInside && index + 2 === depth) children.push(wrapped(details(labels[index + 1])));
    return details(labels[index], shuffle(children), ids[index], allOpen);
  }
  const decoys = labels.slice(1).map(label => details(label));
  return {
    html: "<!doctype html><meta charset=utf-8><title>Local disclosure path</title><h1>Local map</h1>" +
      shuffle([wrapped(branch(0)), wrapped(decoys.join("")), details("Unrelated", "", key(), true),
        '<div hidden>' + details(labels[0]) + "</div>", "<button>" + labels.at(-1) + "</button>"]),
    labels, ids,
  };
}

function modelVisibility(window) {
  // jsdom has no layout engine. Match only these fixtures' hidden attributes and closed
  // disclosures, allowing the first summary of a closed details to remain visible.
  window.Element.prototype.checkVisibility = function () {
    if (this.closest("[hidden],[inert],[aria-hidden=true]")) return false;
    for (let parent = this.parentElement; parent; parent = parent.parentElement) {
      if (parent.matches("details:not([open])") &&
          !(parent.firstElementChild?.matches("summary") && parent.firstElementChild.contains(this))) return false;
    }
    return true;
  };
  window.Element.prototype.getClientRects = function () { return this.checkVisibility() ? [{}] : []; };
}

async function runCase(test, caseSeed, fixtureOptions, expected, perturb) {
  const { html, labels, ids } = fixture(caseSeed, fixtureOptions);
  const page = new JSDOM(html, { url: "http://127.0.0.1/owned", runScripts: "outside-only", pretendToBeVisual: true });
  const w = page.window;
  try {
    modelVisibility(w);
    const trace = [], changes = [], userEvents = [];
    const read = () => Object.fromEntries([...w.document.querySelectorAll("details")].map(d => [d.id, d.open]));
    const observer = new w.MutationObserver(list => { for (const m of list) changes.push(m.target.id); });
    observer.observe(w.document.documentElement, { attributes: true, attributeFilter: ["open"], subtree: true });
    for (const type of ["click", "submit"]) w.document.addEventListener(type, () => userEvents.push(type), true);
    const before = read();
    const invoke = w.eval("(" + disclosureRequest.toString() + ")");
    const session = w.crypto.randomUUID();
    const dispatch = (operation, id, sessionId = session) =>
      invoke({ operation, id, url: w.location.href, session: sessionId, pathMode: true });
    const output = await runDisclosurePath({
      // A caller supplies only the goal labels and a bound request function; fixture IDs and
      // DOM evidence are kept outside the production path.
      segments: labels.map(label => "  " + label.toUpperCase().replace(" ", "   ") + " "),
      request: async (operation, id) => {
        trace.push(operation);
        if (perturb) await perturb({ operation, trace, ids, w, dispatch });
        return dispatch(operation, id);
      },
    });
    await Promise.resolve();
    assert.deepEqual(output, { status: expected.status, verified: expected.verified, total: labels.length });
    const writes = expected.written.map(i => ids[i]);
    assert.deepEqual(read(), { ...before, ...Object.fromEntries(writes.map(id => [id, true])) }, "wrong final DOM");
    assert.deepEqual(changes, writes, "unexpected, repeated or late write");
    assert.deepEqual(userEvents, [], "agent clicked or submitted in the document");
    assert.equal(trace.filter(op => op === "open").length, expected.openCalls ?? writes.length);
    assert.ok(trace.filter(op => op === "observe").length <= labels.length, "too many observations");
    assert.ok(trace.length <= 4 * labels.length, "too many adapter calls");
    if (expected.trace) assert.deepEqual(trace, expected.trace);
    return { test, seed: caseSeed, ...output, writes: writes.length };
  } finally { w.close(); }
}

const cases = [];
for (let variant = 0; variant < 8; ++variant) {
  const depth = variant % 2 + 2;
  cases.push(["opens newly-visible nested labels in scope", seed + variant * 47, { depth }, {
    status: "opened", verified: depth, written: Array.from({ length: depth }, (_, i) => i),
    trace: ["begin", ...Array.from({ length: depth }, (_, i) =>
      ["observe", "open", "verify", ...(i + 1 < depth ? ["advance"] : [])]).flat()],
  }]);
}
cases.push(
  ["fully open path is verified without writes", seed, { depth: 3, allOpen: true },
    { status: "already_open", verified: 3, written: [] }],
  ["duplicate inside the opened parent stops", seed, { duplicateInside: true },
    { status: "ambiguous", verified: 1, written: [0] }],
  ["only a duplicate outside the opened parent exists", seed, { absent: true },
    { status: "not_found", verified: 1, written: [0] }],
  ["a visually identical replacement parent invalidates the path", seed, {},
    { status: "unconfirmed", verified: 1, written: [0], openCalls: 2 },
    ({ operation, trace, ids, w }) => {
      if (operation === "open" && trace.filter(op => op === "open").length === 2) {
        const node = w.document.getElementById(ids[0]);
        node.replaceWith(node.cloneNode(true));
      }
    }],
  ["stop during the next step prevents another write", seed, { depth: 3 },
    { status: "unconfirmed", verified: 1, written: [0], openCalls: 2 },
    ({ operation, trace, dispatch }) => {
      if (operation === "open" && trace.filter(op => op === "open").length === 2) assert.equal(dispatch("stop"), true);
    }],
  ["a displaced session cannot re-enter at a root decoy", seed, {},
    { status: "incomplete", verified: 1, written: [0], trace: ["begin", "observe", "open", "verify", "advance", "observe"] },
    ({ operation, trace, w, dispatch }) => {
      if (operation === "observe" && trace.filter(op => op === "observe").length === 2) {
        assert.equal(dispatch("begin", undefined, w.crypto.randomUUID()), true);
      }
    }],
  ["missing final receipt never replays an action", seed, {},
    { status: "unconfirmed", verified: 1, written: [0, 1] },
    ({ operation, trace, dispatch }) => {
      if (operation === "verify" && trace.filter(op => op === "verify").length === 2) assert.equal(dispatch("stop"), true);
    }],
);
const results = [];
for (const test of cases) {
  try { results.push(await runCase(...test)); }
  catch (error) {
    console.error(JSON.stringify({ kind: "simulated DOM + actual adapter/policy", seed, failed: test[0],
      caseSeed: test[1], passed: results.length }));
    throw error;
  }
}
console.log(JSON.stringify({ kind: "simulated DOM + actual adapter/policy", seed, passed: results.length, results }, null, 2));
