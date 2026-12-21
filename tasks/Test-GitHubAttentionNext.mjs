// Offline digest qualification: all CLI HTTPS reads are replaced with a fake.
import assert from "node:assert/strict";
import { head, item, marker, runCli, sandbox, unrelatedLink as unsafe } from "./fixtures/github-attention-cli.mjs";
import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import test from "node:test";
import { summarizeAttentionNext } from "../tools/github-attention-next.mjs";

const repo = "triple6xseven/ReflexCore";
const web = "https://github.com/" + repo;

const ci = (state, conclusion = null) => ({
  state, conclusion, runId: state === "missing" || state === "unknown" ? null : 70121,
  attempt: state === "missing" || state === "unknown" ? null : 2, url: unsafe,
});
const gate = state => ({ state, ready: state === "clean" });
function row(number, overrides = {}) {
  return {
    number, url: unsafe, headSha: head, draft: false, title: marker, body: unsafe,
    ci: ci("green", "success"), mergeGate: gate("clean"), ...overrides,
  };
}
function report(rows, { prNumber = null, limit = 12, truncated = false, ...rest } = {}) {
  return { repo, scope: { prNumber, limit, truncated }, source: { state: "ok", issues: [] }, rows, ...rest };
}

test("ranks only bounded concrete suggestions and breaks ties by PR number", () => {
  const rows = [
    row(40, { ci: ci("queued"), mergeGate: gate("blocked") }),
    row(27, { ci: ci("failure", "failure") }),
    row(9, { mergeGate: gate("dirty") }),
    row(20, { ci: ci("failure", "timed_out") }),
    row(7, { mergeGate: gate("blocked") }),
    row(6, { ci: ci("unknown") }),
    row(11),
    row(10, { draft: true, mergeGate: gate("draft") }),
    row(14, { mergeGate: gate("closed") }),
  ];
  const result = summarizeAttentionNext(report(rows));
  assert.equal(result.status, "attention");
  assert.deepEqual(result.counts, { actionable: 4, awaitingCi: 1, needsVerification: 1, draft: 1, closed: 1, quiet: 1 });
  assert.deepEqual(result.suggestions.map(({ number, category, reason }) => [number, category, reason]), [
    [9, "actionable", "merge-conflict"],
    [20, "actionable", "ci-failure"],
    [27, "actionable", "ci-failure"],
  ]);
  assert.deepEqual(summarizeAttentionNext(report(rows.slice().reverse())), result);
});

test("cancelled and skipped are not disguised as actual failures", () => {
  const result = summarizeAttentionNext(report([
    row(271, { ci: ci("failure", "cancelled") }),
    row(272, { ci: ci("failure", "skipped") }),
    row(273, { ci: ci("failure", "failure") }),
  ]));
  assert.equal(result.status, "attention");
  assert.deepEqual(result.suggestions.map(({ number, reason }) => [number, reason]), [
    [273, "ci-failure"], [271, "ci-not-green"], [272, "ci-not-green"],
  ]);
  assert.equal(result.suggestions[0].url, web + "/actions/runs/70121");
});

test("pending CI explains generic blocked status but not a specific conflict or stale base", () => {
  const pending = row(271, { ci: ci("queued"), mergeGate: gate("blocked") });
  const queued = summarizeAttentionNext(report([pending]));
  assert.equal(queued.status, "awaiting_ci");
  assert.equal(queued.counts.awaitingCi, 1);
  assert.deepEqual(queued.suggestions, []);
  const running = summarizeAttentionNext(report([
    row(272, { ci: ci("in_progress"), mergeGate: gate("behind") }),
    row(273, { ci: ci("in_progress"), mergeGate: gate("dirty") }),
  ]));
  assert.equal(running.status, "attention");
  assert.deepEqual(running.suggestions.map(({ number, reason }) => [number, reason]),
    [[273, "merge-conflict"], [272, "base-behind"]]);
});

test("green CI cannot clear a blocked/unknown merge gate; a clean quiet sample implies no merge permission", () => {
  const result = summarizeAttentionNext(report([row(271, { mergeGate: gate("blocked") })]));
  assert.equal(result.status, "attention");
  assert.equal(result.counts.quiet, 0);
  assert.deepEqual(result.suggestions[0], {
    number: 271, category: "actionable", reason: "merge-blocked", url: web + "/pull/271",
  });
  const unknown = summarizeAttentionNext(report([row(272, { mergeGate: gate("unknown") })]));
  assert.equal(unknown.counts.needsVerification, 1);
  assert.equal(unknown.suggestions[0].reason, "gate-unknown");
  const clean = summarizeAttentionNext(report([row(271)]));
  assert.equal(clean.status, "quiet");
  assert.equal(clean.counts.quiet, 1);
  assert.deepEqual(clean.suggestions, []);
  assert.doesNotMatch(JSON.stringify(clean), /"ready"|"mergeAuthorized"|"permission"/u);
});

test("a bounded draft-only sample has no actions and does not imply repo-wide coverage", () => {
  const result = summarizeAttentionNext(report([
    row(271, { draft: true, mergeGate: gate("draft"), ci: ci("failure", "failure") }),
    row(272, { draft: true, mergeGate: gate("draft") }),
    row(273, { draft: true, mergeGate: gate("draft") }),
  ], { limit: 3, truncated: true }));
  assert.equal(result.scope.truncated, true);
  assert.equal(result.counts.draft, 3);
  assert.equal(result.counts.actionable, 0);
  assert.equal(result.counts.quiet, 0);
  assert.deepEqual(result.suggestions, []);
});

test("partial and unavailable sources cannot claim quiet; uncertainty is not a failed test", () => {
  const partial = summarizeAttentionNext(report([
    row(271),
    row(272, { ci: ci("failure", "failure"), sourceIssue: "timeout" }),
    row(273, { ci: ci("failure", "failure") }),
  ], { source: { state: "partial", issues: [{ code: "timeout", number: 272 }] } }));
  assert.equal(partial.status, "incomplete");
  assert.equal(partial.sourceState, "partial");
  assert.equal(partial.counts.actionable, 1);
  assert.equal(partial.counts.needsVerification, 1);
  assert.deepEqual(partial.suggestions.map(({ number, category, reason }) => [number, category, reason]), [
    [273, "actionable", "ci-failure"], [272, "needs_verification", "source-issue"],
  ]);
  const unavailable = summarizeAttentionNext(report([], { source: { state: "unavailable", issues: [] } }));
  assert.equal(unavailable.status, "incomplete");
  assert.equal(unavailable.sourceState, "unavailable");
});

test("output discards supplied URLs and free text; malformed evidence cannot be a quiet receipt", () => {
  const result = summarizeAttentionNext(report([row(271, { ci: ci("failure", "failure") })]));
  assert.equal(result.suggestions[0].url, web + "/actions/runs/70121");
  assert.ok(!JSON.stringify(result).includes(marker) && !JSON.stringify(result).includes(unsafe));
  for (const candidate of [
    report([row(271)], { repo: "unrelated/Repo" }),
    report([row(271, { headSha: unsafe })]),
    report([row(271, { ci: { ...ci("green"), conclusion: marker } })]),
  ]) {
    let output, issue;
    try { output = summarizeAttentionNext(candidate); } catch (error) { issue = error; }
    if (issue) {
      assert.ok(!String(issue).includes(unsafe) && !String(issue).includes(marker));
      continue;
    }
    assert.notEqual(output.status, "quiet");
    assert.ok(!JSON.stringify(output).includes(unsafe) && !JSON.stringify(output).includes(marker));
  }
});

function cli(args, { gate = "blocked", readFailure, runFailure } = {}) {
  return runCli(args, { pulls: [item({ gate, runFailure: runFailure && 503 })], readFailure });
}

test("real CLI digests a mocked exact-head green as blocked and constructs the known URL", () => {
  const result = cli(["--next", "--pr", "271", "--json"]);
  assert.equal(result.status, 0);
  assert.equal(result.stderr.match(/fixture GET/gu)?.length, 3);
  const out = JSON.parse(result.stdout);
  assert.equal(out.status, "attention");
  assert.equal(out.scope.prNumber, 271);
  assert.deepEqual(out.suggestions, [{ number: 271, category: "actionable", reason: "merge-blocked", url: web + "/pull/271" }]);
});

test("real CLI human quiet receipt says the suggestion is read-only, not merge authorization", () => {
  const result = cli(["--next", "--pr", "271"], { gate: "clean" });
  assert.equal(result.status, 0);
  assert.match(result.stdout, /Read-only suggestions; not authorization to merge\./u);
  assert.doesNotMatch(result.stdout, /ready to merge/iu);
});

test("real CLI unavailable and partial reads are incomplete rather than no-work claims", () => {
  for (const settings of [{ readFailure: true }, { runFailure: true }]) {
    const result = cli(["--next", "--pr", "271", "--json"], settings);
    const out = JSON.parse(result.stdout);
    assert.equal(out.status, "incomplete");
    assert.notEqual(out.sourceState, "ok");
    if (settings.readFailure) assert.equal(result.status, 1);
    assert.doesNotMatch(result.stdout + result.stderr, /no work|no blockers|nothing to do|ready to merge/iu);
  }
});

test("real CLI rejects --next combined with --changes before any HTTP or state change", async t => {
  const dir = await sandbox(t);
  const path = join(dir, "owned-baseline.json");
  const sentinel = Buffer.from("owned fixture; do not touch");
  await writeFile(path, sentinel);
  for (const flags of [
    ["--next", "--changes", path, "--json"],
    ["--changes", path, "--next", "--json"],
  ]) {
    const result = cli(flags);
    assert.equal(result.status, 2);
    assert.doesNotMatch(result.stderr, /fixture GET/u);
    assert.deepEqual(await readFile(path), sentinel);
  }
});
