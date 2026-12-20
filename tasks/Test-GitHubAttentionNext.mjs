// Offline digest qualification: all CLI HTTPS reads are replaced with a fake.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { summarizeAttentionNext } from "../tools/github-attention-next.mjs";

const repo = "triple6xseven/ReflexCore";
const web = "https://github.com/" + repo;
const marker = "ghp_" + "Z".repeat(36);
const unsafe = "https://not-github.invalid/test-only";
const head = "7".repeat(40);
const script = fileURLToPath(new URL("../tools/github-attention.mjs", import.meta.url));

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

function mockFetch(settings) {
  const api = "https://api.github.com";
  const path = "/repos/triple6xseven/ReflexCore";
  const repo = { id: 85011, name: "ReflexCore", full_name: "triple6xseven/ReflexCore" };
  const n = 271;
  const pr = {
    number: n, id: 10000 + n, state: "open", draft: false, title: settings.marker, html_url: settings.unsafe,
    mergeable: true, mergeable_state: settings.gate,
    head: { ref: "dot/test", sha: settings.head, repo },
    base: { ref: "main", sha: "1".repeat(40), repo },
  };
  const reply = (value, status = 200) =>
    new Response(JSON.stringify(value), { status, headers: { "content-type": "application/json" } });
  globalThis.fetch = async (input, init) => {
    process.stderr.write("fixture GET\n");
    const uri = new URL(input);
    if (uri.origin !== api || init.method !== "GET" || init.redirect !== "error") throw Error("offline fixture route");
    if (settings.readFailure) return reply({ message: settings.marker }, 500);
    if (uri.pathname === path + "/pulls/" + n) return reply(pr);
    if (uri.pathname === path + "/actions/workflows/windows-runtime.yml/runs") {
      if (settings.runFailure) return reply({ message: settings.marker }, 503);
      return reply({ total_count: 1, workflow_runs: [{
        id: 70100, name: "Windows runtime", path: ".github/workflows/windows-runtime.yml",
        event: "pull_request", status: "completed", conclusion: "success",
        created_at: "2026-12-20T12:53:00Z", run_attempt: 1, head_sha: settings.head,
        head_branch: pr.head.ref, head_repository: repo, repository: repo, html_url: settings.unsafe,
        pull_requests: [{ number: pr.number, id: pr.id, head: pr.head, base: pr.base }],
      }] });
    }
    throw Error("offline fixture unexpected API path");
  };
}

function cli(args, settings = {}) {
  const conf = { head, marker, unsafe, gate: "blocked", ...settings };
  const preload = "(" + mockFetch.toString() + ")(" + JSON.stringify(conf) + ");";
  const result = spawnSync(process.execPath, ["--import", "data:text/javascript," + encodeURIComponent(preload),
    script, ...args],
  { encoding: "utf8", timeout: 5000, env: { ...process.env, GH_TOKEN: marker, NODE_OPTIONS: "" } });
  assert.ifError(result.error);
  assert.ok(!(result.stdout + result.stderr).includes(marker));
  assert.ok(!(result.stdout + result.stderr).includes(unsafe));
  return result;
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
  const dir = await mkdtemp(join(tmpdir(), "reflex-attention-next-"));
  t.after(() => rm(dir, { recursive: true, force: true }));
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
