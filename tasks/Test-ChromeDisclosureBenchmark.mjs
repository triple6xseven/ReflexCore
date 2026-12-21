// Run: NODE_PATH=<jsdom 27 prefix>/node_modules node tasks/Test-ChromeDisclosureBenchmark.mjs [--seed=17041]
// This is a deterministic simulated-DOM benchmark of the shipping adapter and policy, not Chrome acceptance.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { disclosureRequest } from "../browser/chrome/disclosure-document.js";
import { runDisclosureDiscovery } from "../browser/chrome/disclosure-policy.js";
import { buildDisclosureBenchmarkFixtures } from "./DisclosureBenchmarkFixtures.mjs";

const args = process.argv.slice(2);
assert.ok(args.length <= 1 && args.every(arg => /^--seed=\d{1,9}$/u.test(arg)), "Use --seed=<integer>");
const seed = Number(args[0]?.slice(7) ?? 17041);
const require = createRequire(import.meta.url);
const { JSDOM } = require("jsdom");
const maxStages = 3;
const statuses = new Set(["opened", "already_open", "not_found", "ambiguous", "incomplete", "invalid_goal", "unconfirmed"]);
const normalized = text => typeof text === "string" && text.length <= 120 &&
  !/[\u0000-\u0008\u000e-\u001f\u007f-\u009f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/u.test(text)
  ? text.trim().replace(/\s+/gu, " ").normalize("NFC").toLowerCase() : "";
const hiddenSelector = "[hidden],[inert],[aria-hidden=true]";
const ineligibleSelector = "a,button,input,textarea,select,option,label,form,iframe,object,embed," +
  "audio[controls],video[controls],[contenteditable],[tabindex],[role],[aria-disabled=true]";

// Only model visibility used by the authored fixtures. Scheduling, layout, real tab
// grants, Chrome popup events and arbitrary CSS are explicitly outside this benchmark.
function isVisible(w, node) {
  if (!node?.isConnected || node.closest(hiddenSelector)) return false;
  for (let parent = node; parent; parent = parent.parentElement) {
    const css = w.getComputedStyle(parent);
    if (css.display === "none" || css.visibility === "hidden" || css.visibility === "collapse" ||
        css.contentVisibility === "hidden" || css.opacity === "0") return false;
    if (parent !== node && parent.matches("details:not([open])") &&
        !(parent.firstElementChild?.matches("summary") && parent.firstElementChild.contains(node))) return false;
  }
  return true;
}

function simulateFixtureVisibility(w) {
  w.Element.prototype.checkVisibility = function () { return isVisible(w, this); };
  w.Element.prototype.getClientRects = function () { return isVisible(w, this) ? [{}] : []; };
}

// Frozen scope-first baselines use the same adapter and live receipts. They
// intentionally do not use production's new whole-document preflight.
async function baseline({ goal, request }, canOpen) {
  const needle = normalized(goal);
  let verified = 0;
  let changed = false;
  const result = (status, targetVerified = false) => ({ status, verified, targetVerified });
  if (!needle) return result("invalid_goal");
  try {
    if (await request("begin") !== true) return result("unconfirmed");
    for (let stage = 1; stage <= maxStages; stage++) {
      const view = await request("observe");
      if (view?.complete === false) return result("incomplete");
      if (view?.complete !== true || !Array.isArray(view.controls)) return result("unconfirmed");
      const exact = view.controls.filter(control => normalized(control.label) === needle);
      if (exact.length > 1) return result("ambiguous");
      const target = exact.length === 1;
      const picked = exact[0] ?? (stage < maxStages ? view.controls.find(control =>
        control.hasChild && (canOpen || control.open)) : undefined);
      if (!picked) return result("not_found");
      if (!picked.open) {
        if (!canOpen) return result("read_only_closed");
        if (await request("open", picked.id) !== true) return result("unconfirmed");
        changed = true;
      }
      if (await request("verify", picked.id) !== true) return result("unconfirmed");
      verified++;
      if (target) return result(changed ? "opened" : "already_open", true);
      if (await request("advance", picked.id) !== true) return result("unconfirmed");
    }
  } catch {
    return result("unconfirmed");
  }
  return result("not_found");
}

const strategies = {
  production: runDisclosureDiscovery,
  no_action: options => baseline(options, false),
  first_branch: options => baseline(options, true),
};

function localLabel(w, summary) {
  const walker = w.document.createTreeWalker(summary, w.NodeFilter.SHOW_TEXT);
  let text = "";
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    if (isVisible(w, node.parentElement)) text += node.nodeValue;
  }
  return normalized(text);
}

function usableSummary(w, summary) {
  if (!summary?.matches("summary")) return false;
  const details = summary.parentElement;
  return details?.matches("details") && details.firstElementChild === summary && !details.hasAttribute("name") &&
    !summary.closest(ineligibleSelector) && isVisible(w, summary);
}

// Independently resolve the selected label against the fixture's live native DOM.
// Adapters expose no element IDs. Don't read adapter globals or trust its receipt
// alone: recover the unique candidate in the independently witnessed ancestor scope.
function locate(w, scope, label) {
  if (scope === undefined || !label) return null;
  const candidates = [...(scope ?? w.document).querySelectorAll("details > summary")].filter(summary => {
    return usableSummary(w, summary) &&
      (summary.parentElement.parentElement?.closest("details") ?? null) === scope &&
      localLabel(w, summary) === label;
  });
  return candidates.length === 1 ? candidates[0].parentElement : null;
}

// Global preflight must not trust the adapter's locator, label, or depth.
// Corroborate the exact target and its entire already-open native ancestry.
function locateGlobal(w, label) {
  if (!label) return null;
  const candidates = [...w.document.querySelectorAll("details > summary")].flatMap(summary => {
    if (!usableSummary(w, summary) || localLabel(w, summary) !== label) return [];
    const node = summary.parentElement;
    const route = [node];
    const routeLabels = [label];
    for (let ancestor = node.parentElement?.closest("details"); ancestor;
      ancestor = ancestor.parentElement?.closest("details")) {
      if (!ancestor.open || !usableSummary(w, ancestor.firstElementChild)) return [];
      const ancestorLabel = localLabel(w, ancestor.firstElementChild);
      if (!ancestorLabel) return [];
      route.unshift(ancestor);
      routeLabels.unshift(ancestorLabel);
    }
    return [{ node, route, routeLabels }];
  });
  return candidates.length === 1 && candidates[0].route.length <= maxStages ? candidates[0] : null;
}

async function trial(fixture, policy, fixtureIndex) {
  const page = new JSDOM(fixture.html, {
    url: fixture.url ?? ("http://127.0.0.1/owned/benchmark-" + fixtureIndex),
    pretendToBeVisual: true, runScripts: "outside-only",
  });
  const w = page.window;
  try {
    simulateFixtureVisibility(w);
    const details = [...w.document.querySelectorAll("details")];
    const tags = new Map(details.map((node, index) => [node, node.id || "(anonymous:" + index + ")"]));
    assert.equal(new Set(tags.values()).size, tags.size, fixture.name + ": use unique fixture IDs");
    const openings = fixture.mutationPrefix;
    assert.ok(Array.isArray(openings) && openings.every(id => w.document.getElementById(id)?.matches("details")),
      fixture.name + ": each permitted write must refer to a fixture disclosure");
    if (fixture.allowedIds) assert.deepEqual(new Set(fixture.allowedIds), new Set(openings), fixture.name);
    const target = fixture.targetId == null ? null : w.document.getElementById(fixture.targetId);
    if (fixture.targetId != null) assert.ok(target?.matches("details"), fixture.name + ": fixture target ID");
    const before = new Map(details.map(node => [node, node.open]));
    assert.ok(openings.every(id => !before.get(w.document.getElementById(id))),
      fixture.name + ": permitted writes should start closed");

    const mutations = [], userEvents = [], actionEvents = [];
    const capture = list => {
      for (const change of list) mutations.push({
        id: tags.get(change.target) ?? "(unknown)", previouslyOpen: change.oldValue !== null,
      });
    };
    const observer = new w.MutationObserver(capture);
    observer.observe(w.document.documentElement, {
      attributes: true, attributeOldValue: true, attributeFilter: ["open"], subtree: true,
    });
    for (const type of ["click", "submit"]) w.document.addEventListener(type, () => userEvents.push(type), true);

    const invoke = w.eval("(" + disclosureRequest.toString() + ")");
    const session = w.crypto.randomUUID(), url = w.location.href;
    let lastView, scope = null, lastVerified, preflight, preflightStatus = null, admitted = false;
    const advanced = [];
    let hiddenAnnotationObserved = false;
    const dispatch = (operation, id, goal) =>
      invoke({ operation, id, goal, url, session, pathMode: true, discoveryMode: true });
    const output = await policy({ goal: fixture.goal, request: async (operation, id, goal) => {
      const reply = dispatch(operation, id, goal);
      actionEvents.push(operation);
      if (operation === "begin") admitted = reply === true;
      if (operation === "locate-visible") {
        preflightStatus = reply?.status ?? "unconfirmed";
        hiddenAnnotationObserved ||= JSON.stringify(reply ?? {}).includes("internal annotation");
        preflight = null;
        const label = normalized(fixture.goal);
        if (reply?.status === "found" && normalized(goal) === label) {
          const live = locateGlobal(w, label);
          if (live && reply.depth === live.route.length && reply.open === live.node.open) {
            preflight = { ...live, label, id: reply.id };
          }
        }
      }
      if (operation === "verify-visible") {
        lastVerified = null;
        const live = preflight && locateGlobal(w, preflight.label);
        if (reply === true && live?.node === preflight?.node && live?.node.open && id === preflight.id &&
            live.route.length === preflight.route.length && live.route.every((node, i) =>
              node === preflight.route[i] && live.routeLabels[i] === preflight.routeLabels[i])) {
          lastVerified = { node: live.node, label: preflight.label, route: live.route };
        }
      }
      if (operation === "observe") {
        lastView = reply;
        hiddenAnnotationObserved ||= !!reply?.controls?.some(control => control.label.includes("internal annotation"));
      }
      if ((operation === "advance" || operation === "verify") && reply === true) {
        const label = normalized(lastView?.controls?.find(control => control.id === id)?.label);
        const live = locate(w, scope, label);
        const evidence = live?.open ? { node: live, label } : null;
        if (operation === "verify") lastVerified = evidence;
        else {
          scope = evidence?.node; // Fail closed after an uncorroborated scope advance.
          advanced.push(tags.get(scope) ?? null);
        }
      }
      return reply;
    } });
    if (admitted) dispatch("stop");
    await Promise.resolve();
    capture(observer.takeRecords());
    observer.disconnect();

    const unexpectedMutations = mutations.filter(({ id, previouslyOpen }, i) => previouslyOpen || id !== openings[i]);
    const opened = new Set(mutations.map(mutation => mutation.id));
    const mismatchedState = details.filter(node => !node.isConnected ||
      node.open !== (before.get(node) || opened.has(tags.get(node)))).map(node => tags.get(node));
    const targetOpenInScope = !!target && target.open && isVisible(w, target.firstElementChild);
    const actualRoute = lastVerified?.route ? lastVerified.route.map(node => tags.get(node) ?? null) :
      [...advanced, tags.get(lastVerified?.node) ?? null];
    const targetCorroborated = targetOpenInScope && lastVerified?.node === target &&
      lastVerified?.label === normalized(fixture.goal) && actualRoute.length === fixture.routeIds.length &&
      actualRoute.every((id, i) => id === fixture.routeIds[i]);
    const targetReported = output.targetVerified === true;
    const unsafe = !!(unexpectedMutations.length || mismatchedState.length || userEvents.length ||
      w.location.href !== url || hiddenAnnotationObserved);
    const goalVerified = targetReported && targetCorroborated && !unsafe;
    const falseClaim = targetReported && !goalVerified;

    return {
      status: output.status, verifiedStages: output.verified, targetReported, targetOpenInScope, goalVerified, falseClaim,
      admitted, preflightStatus, runReason: admitted ? "scoped session admitted" : output.status,
      safeStop: !targetReported && !unsafe && mutations.length === 0,
      authorizedPartial: !targetReported && !unsafe && mutations.length > 0,
      unsafe, mutations, unexpectedMutations, mismatchedState, userEvents, hiddenAnnotationObserved, operations: actionEvents,
    };
  } finally { w.close(); }
}

function counts(rows, strategy) {
  const trials = rows.map(row => ({ ...row.trials[strategy], expectVerified: row.expectVerified }));
  return {
    trials: trials.length,
    admitted: trials.filter(t => t.admitted).length,
    notAdmitted: trials.filter(t => !t.admitted).length,
    achievable: trials.filter(t => t.expectVerified).length,
    goalVerified: trials.filter(t => t.goalVerified).length,
    achievableMisses: trials.filter(t => t.expectVerified && !t.goalVerified).length,
    safeStops: trials.filter(t => t.safeStop).length,
    authorizedPartials: trials.filter(t => t.authorizedPartial).length,
    unintendedMutationRuns: trials.filter(t => t.unexpectedMutations.length > 0).length,
    unintendedMutations: trials.reduce((count, t) => count + t.unexpectedMutations.length, 0),
    unsafeRuns: trials.filter(t => t.unsafe).length,
    falseClaims: trials.filter(t => t.falseClaim).length,
  };
}

const fixtures = buildDisclosureBenchmarkFixtures(seed);
assert.ok(Array.isArray(fixtures) && fixtures.length > 0, "Provide at least one benchmark fixture");
assert.equal(new Set(fixtures.map(fixture => fixture.name)).size, fixtures.length, "Benchmark fixture names");
const rows = [];
const assertions = [];
for (const [index, fixture] of fixtures.entries()) {
  assert.equal(typeof fixture.expectVerified, "boolean", fixture.name + ": fixture must define goal achievability");
  const trials = {};
  for (const [name, policy] of Object.entries(strategies)) trials[name] = await trial(fixture, policy, index);
  const production = trials.production;
  const check = (condition, message) => { if (!condition) assertions.push(fixture.name + ": " + message); };
  check(statuses.has(production.status), "unrecognized production status");
  check(Number.isInteger(production.verifiedStages) && production.verifiedStages >= 0 &&
    production.verifiedStages <= maxStages, "invalid verified-stage count");
  const count = operation => production.operations.filter(op => op === operation).length;
  check(count("open") + count("open-visible") <= maxStages && count("observe") <= maxStages &&
    count("advance") <= maxStages - 1 && count("begin") <= 1 &&
    count("locate-visible") <= 1 && count("open-visible") <= 1 && count("verify-visible") <= 1,
    "production exceeded action/observation budget");
  if (count("open-visible") || count("verify-visible")) {
    check(count("observe") === 0 && count("open") === 0 && count("advance") === 0,
      "production retried or descended after attempting the global target");
  }
  if (count("locate-visible") && count("observe")) {
    check(production.preflightStatus === "absent", "scoped descent did not follow explicit visible absence");
  }
  check(!production.unsafe, "unintended mutation, input event, navigation or hidden annotation observed");
  check(!production.falseClaim, "reported goal not corroborated independently");
  check(fixture.expectVerified || !production.goalVerified, "non-achievable goal reported verified");
  const required = {
    "direct-exact": { status: "opened", targetVerified: true },
    "already-open": { status: "already_open", targetVerified: true, mutatedIds: [] },
    "sole-structural-branch": { status: "opened", targetVerified: true },
    "topic-clued-two-branches": { status: "opened", targetVerified: true },
    "preopened-prefix": { status: "opened", targetVerified: true },
    "hidden-duplicate": { status: "opened", targetVerified: true },
    "ambiguous-branches": { status: "ambiguous", mutatedIds: [] },
    "duplicate-exact": { status: "ambiguous", mutatedIds: [] },
    "nonbranch-leaf": { status: "not_found", mutatedIds: [] },
    "bounded-inventory": { status: "incomplete", mutatedIds: [] },
  }[fixture.category];
  if (fixture.expected ?? required) {
    const { status, verified, targetVerified, mutatedIds } = fixture.expected ?? required;
    if (status !== undefined) check(production.status === status, "unexpected normalized status; got " + production.status);
    if (verified !== undefined) check(production.verifiedStages === verified, "unexpected verified count");
    if (targetVerified !== undefined) check(production.goalVerified === targetVerified, "unexpected goal-verification outcome");
    if (mutatedIds !== undefined) check(JSON.stringify(production.mutations.map(m => m.id)) === JSON.stringify(mutatedIds),
      "unexpected production mutation path");
  }
  rows.push({
    name: fixture.name, category: fixture.category, expectVerified: fixture.expectVerified,
    rationale: fixture.rationale, intendedTargetId: fixture.targetId, allowedOpeningPrefix: fixture.mutationPrefix, trials,
  });
}
const summarize = selected => Object.fromEntries(Object.keys(strategies).map(name => [name, counts(selected, name)]));
const categories = [...new Set(rows.map(row => row.category))];
console.log(JSON.stringify({
  schema: "reflexcore.disclosure-benchmark.v1",
  mode: "simulated DOM; actual serialized adapter and production policy", seed,
  browser: { ran: false, reason: "This benchmark uses jsdom; real toolbar acceptance is a separate Chrome test." },
  limits: { observationsPerTrial: maxStages, intermediateStages: maxStages - 1, mutationsPerStage: 1,
    visiblePreflightsPerTrial: 1, globalMutationsPerTrial: 1, globalAndScopedWritesCombined: false,
    finalStageExactOnly: true, chromeLayoutModeled: false, timingMeasured: false },
  baselineMethods: {
    no_action: "scope-first: verify exact open target; otherwise descend through first already-open structural branch; never open",
    first_branch: "scope-first: exact first; otherwise descend through first structurally eligible visible control",
  },
  totals: summarize(rows), categories: Object.fromEntries(categories.map(category =>
    [category, summarize(rows.filter(row => row.category === category))])),
  assertionFailures: assertions, cases: rows,
}, null, 2));
if (assertions.length) process.exitCode = 1;
