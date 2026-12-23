// Offline: no GitHub credentials, sockets, or live API requests are needed.
// node --test tasks/Test-GitHubAttention.mjs
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { assertNoFixtureHost } from "./fixtures/github-attention-cli.mjs";
import { readAttention } from "../tools/github-attention-client.mjs";
import { summarizePull } from "../tools/github-attention-policy.mjs";

const repo = "triple6xseven/ReflexCore";
const api = "https://api.github.com";
const web = "https://github.com/" + repo;
const repoPath = "/repos/" + repo;
const pulls = repoPath + "/pulls";
const workflows = repoPath + "/actions/workflows/windows-runtime.yml/runs";
const head = "7".repeat(40);
const changedHead = "8".repeat(40);
const fakeToken = "ghp_" + "Z".repeat(36);
const prId = 90102771;
const repoId = 7783018;
const number = 271;
const coreRepo = { id: repoId, full_name: repo, name: "ReflexCore" };
const prUrl = api + pulls + "/" + number;
const hostileLink = "https://not-github.invalid/attention";

function pull(overrides = {}) {
  return {
    id: prId, number, state: "open", draft: false, mergeable: true, mergeable_state: "clean",
    title: "Offline fixture", html_url: web + "/pull/" + number, url: prUrl,
    updated_at: "2026-12-20T13:00:00Z",
    head: { sha: head, ref: "dot/test", repo: coreRepo },
    base: { sha: "1".repeat(40), ref: "main", repo: coreRepo },
    ...overrides,
  };
}
function entry({ prNumber = number, id = prId, sha = head } = {}) {
  return { number: prNumber, id, url: api + pulls + "/" + prNumber, head: { sha }, base: { repo: { id: repoId } } };
}
function workflow(overrides = {}) {
  const values = {
    id: 700101, run_number: 14, run_attempt: 1, name: "Windows runtime", event: "pull_request",
    created_at: "2026-12-20T13:05:00Z", updated_at: "2026-12-20T13:10:00Z",
    status: "completed", conclusion: "success",
    head_sha: head, repository: coreRepo, head_repository: coreRepo, pull_requests: [entry()],
    ...overrides,
  };
  return { html_url: web + "/actions/runs/" + values.id, ...values };
}
function json(body, { status = 200, headers = {} } = {}) {
  return new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json", ...headers } });
}
function mockRepository({ details = [pull()], runs = [workflow()], workflowReply, firstReply } = {}) {
  const calls = [];
  let reads = 0;
  const fetchImpl = async (input, init = {}) => {
    const url = new URL(input);
    calls.push({ path: url.pathname, url, init });
    assert.equal(url.origin, api);
    assert.equal(url.username + url.password + url.hash, "");
    assert.equal(init.method, "GET");
    assert.equal(init.redirect, "error");
    assert.equal(init.credentials, "omit");
    assert.ok(init.signal instanceof AbortSignal);
    assert.equal(init.body, undefined);
    assert.equal(new Headers(init.headers).get("authorization"), "Bearer " + fakeToken);
    assert.ok(!url.href.includes(fakeToken));
    if (calls.length === 1 && firstReply) return firstReply();
    if (url.pathname === pulls) {
      assert.equal(url.searchParams.get("state"), "open");
      return json([details[0]]);
    }
    if (url.pathname === pulls + "/" + number) {
      assert.equal(url.search, "");
      return json(details[Math.min(reads++, details.length - 1)]);
    }
    if (url.pathname === workflows) {
      assert.equal(url.searchParams.get("head_sha"), head);
      assert.equal(url.searchParams.get("event"), "pull_request");
      assert.ok(["1", "2"].includes(url.searchParams.get("page") ?? "1"));
      return workflowReply ? workflowReply(url) : json({ total_count: runs.length, workflow_runs: runs });
    }
    throw Error("Unexpected route in offline GitHub fixture");
  };
  return { calls, fetchImpl };
}
function summary(pr, runs) {
  return summarizePull(pr, runs, { repo });
}
function forbidGlobalFetch(t) {
  t.mock.method(globalThis, "fetch", async () => { throw Error("This test must stay offline"); });
}

test("exact Windows runtime success does not claim a blocked merge gate is ready", () => {
  const ci = workflow();
  const blocked = summary(pull({ mergeable_state: "blocked" }), [ci]);
  const clean = summary(pull(), [ci]);
  assert.equal(blocked.ci.state, "green");
  assert.deepEqual(blocked.mergeGate, { state: "blocked", ready: false });
  assert.equal(clean.ci.state, "green");
  assert.deepEqual(clean.mergeGate, { state: "clean", ready: true });
});

test("queued, checked but missing, stale-only, and unavailable remain distinct receipts", () => {
  assert.equal(summary(pull(), [workflow({ status: "queued", conclusion: null })]).ci.state, "queued");
  assert.equal(summary(pull(), []).ci.state, "missing");
  const stale = workflow({ head_sha: changedHead, pull_requests: [entry({ sha: changedHead })] });
  assert.equal(summary(pull(), [stale]).ci.state, "unknown");
  assert.equal(summary(pull(), null).ci.state, "unknown");
});

test("strictly newer rerun supersedes older green even on the same head", () => {
  const old = workflow({ id: 700122, status: "completed", conclusion: "success" });
  const queuedRerun = workflow({ id: 700122, run_attempt: 2, status: "queued", conclusion: null,
    updated_at: "2026-12-20T13:12:00Z" });
  const current = summary(pull(), [old, queuedRerun]).ci;
  assert.equal(current.state, "queued");
  assert.equal(current.runId, queuedRerun.id);
  assert.equal(current.attempt, 2);
  const startedLater = workflow({ id: 700121, created_at: "2026-12-20T13:15:00Z",
    status: "in_progress", conclusion: null });
  assert.equal(summary(pull(), [startedLater, old]).ci.state, "in_progress");
});

test("a malformed potentially newer exact run prevents falling back to an old green receipt", () => {
  const unknownOrder = workflow({ id: 700103, created_at: "invalid date" });
  assert.equal(summary(pull(), [workflow(), unknownOrder]).ci.state, "unknown");
});

test("impossible calendar times cannot order an exact-head run or produce green", async t => {
  forbidGlobalFetch(t);
  for (const created_at of ["2026-02-29T12:00:00Z", "2026-04-31T12:00:00Z", "2026-12-20T24:00:00Z"]) {
    const { fetchImpl } = mockRepository({ runs: [workflow({ created_at })] });
    const report = await readAttention({ prNumber: number, fetchImpl, token: fakeToken });
    assert.equal(report.rows[0].ci.state, "unknown", created_at);
    assert.equal(report.rows[0].ci.runId, null);
  }
  for (const created_at of ["2028-02-29T12:00:00Z", "2026-12-20T23:59:59.1Z"]) {
    assert.equal(summary(pull(), [workflow({ created_at })]).ci.state, "green", created_at);
  }
});

test("same SHA from an unrelated PR must never supply a green result", () => {
  const unrelated = workflow({ pull_requests: [entry({ prNumber: 272, id: prId + 1 })] });
  const observed = summary(pull(), [unrelated]).ci;
  assert.notEqual(observed.state, "green");
  assert.notEqual(observed.runId, unrelated.id);
});

test("explicit workflow name or workflow path conflicts invalidate the receipt", () => {
  const valid = workflow({ path: ".github/workflows/windows-runtime.yml@refs/heads/main" });
  assert.equal(summary(pull(), [valid]).ci.state, "green");
  for (const change of [
    { name: "Windows preview" }, { path: ".github/workflows/windows-preview.yml@refs/heads/main" },
  ]) assert.equal(summary(pull(), [{ ...valid, ...change }]).ci.state, "unknown");
});

test("matching fork origin is accepted, but explicit source repository or base revision conflicts are unknown", () => {
  const fork = { id: repoId + 1, full_name: "fixture-contributor/ReflexCore" };
  const branch = { ...pull().head, repo: fork };
  const pr = pull({ head: branch });
  const prEntry = { ...entry(), head: { ...branch }, base: { ...pr.base } };
  const valid = workflow({ head_branch: branch.ref, head_repository: fork, pull_requests: [prEntry] });
  assert.equal(summary(pr, [valid]).ci.state, "green");
  assert.equal(summary(pr, [{ ...valid, head_repository: coreRepo }]).ci.state, "unknown");
  assert.equal(summary(pr, [{ ...valid, pull_requests: [{ ...prEntry,
    head: { ...branch, repo: coreRepo },
  }] }]).ci.state, "unknown");
  for (const mismatch of [{ ref: "wrong-base" }, { sha: "4".repeat(40) }]) {
    const wrongBase = { ...prEntry, base: { ...prEntry.base, ...mismatch } };
    assert.equal(summary(pr, [{ ...valid, pull_requests: [wrongBase] }]).ci.state, "unknown");
  }
});

test("newer possible exact-head run with unbound PR association precludes an older verified green", () => {
  const green = workflow();
  const newer = workflow({ id: 700139, created_at: "2026-12-20T13:13:00Z",
    status: "queued", conclusion: null, pull_requests: [] });
  assert.equal(summary(pull(), [green, newer]).ci.state, "unknown");
  const older = { ...newer, created_at: "2026-12-20T13:04:00Z" };
  assert.equal(summary(pull(), [green, older]).ci.state, "green");
  const provenOther = { ...newer, pull_requests: [entry({ prNumber: 272, id: prId + 1 })] };
  assert.equal(summary(pull(), [green, provenOther]).ci.state, "green");
});

test("PR and runtime links are constructed from authorized repository identity, not returned HTML URLs", () => {
  const ci = workflow({ html_url: hostileLink, url: hostileLink });
  const output = summary(pull({ title: "malicious metadata", html_url: hostileLink }), [ci]);
  assert.equal(output.url, web + "/pull/" + number);
  assert.equal(output.ci.url, web + "/actions/runs/" + ci.id);
  assertNoFixtureHost(JSON.stringify(output));
});

test("collection obtains a bounded GET list, reads exact-head CI and confirms the current PR", async t => {
  forbidGlobalFetch(t);
  const { calls, fetchImpl } = mockRepository();
  const output = await readAttention({ limit: 3, token: fakeToken, fetchImpl });
  assert.equal(output.repo, repo);
  assert.equal(output.source.state, "ok");
  assert.equal(output.rows.length, 1);
  assert.equal(output.rows[0].number, number);
  assert.equal(output.rows[0].ci.state, "green");
  assert.deepEqual(calls.map(c => c.path), [pulls, pulls + "/" + number, workflows, pulls + "/" + number]);
  assert.equal(calls[0].url.searchParams.get("per_page"), "4");
  assert.ok(!JSON.stringify(output).includes(fakeToken));
});

test("a real head change between the two PR GETs invalidates an otherwise exact success", async t => {
  forbidGlobalFetch(t);
  const { calls, fetchImpl } = mockRepository({
    details: [pull(), pull({ head: { ...pull().head, sha: changedHead } })],
  });
  const output = await readAttention({ prNumber: number, token: fakeToken, fetchImpl });
  assert.deepEqual(calls.map(c => c.path), [pulls + "/" + number, workflows, pulls + "/" + number]);
  assert.equal(output.rows.length, 1);
  assert.equal(output.rows[0].ci.state, "unknown");
  assert.notEqual(output.rows[0].ci.runId, workflow().id);
  assert.notEqual(output.source.state, "ok");
});

for (const status of [429, 403, 500]) {
  test("HTTP " + status + " from the exact workflow endpoint cannot masquerade as success", async t => {
    forbidGlobalFetch(t);
    const { fetchImpl } = mockRepository({
      workflowReply: () => json({ message: fakeToken, workflow_runs: [workflow()] }, {
        status, headers: status === 429 ? { "retry-after": "120" } :
          status === 403 ? { "x-ratelimit-remaining": "0" } : {},
      }),
    });
    const output = await readAttention({ prNumber: number, token: fakeToken, fetchImpl });
    assert.equal(output.rows.length, 1);
    assert.equal(output.rows[0].ci.state, "unknown");
    assert.notEqual(output.source.state, "ok");
    assert.ok(!JSON.stringify(output).includes(fakeToken));
  });
}

test("reads only computed bounded page URLs even when the API Link header points outside GitHub", async t => {
  forbidGlobalFetch(t);
  const old = Array.from({ length: 20 }, (_, i) => workflow({ id: 700200 + i }));
  const newer = workflow({
    id: 700250, created_at: "2026-12-20T13:16:00Z", status: "queued", conclusion: null,
  });
  const { calls, fetchImpl } = mockRepository({
    workflowReply: url => url.searchParams.get("page") === "1"
      ? json({ total_count: 21, workflow_runs: old }, { headers: { link: "<" + hostileLink + '>; rel="next"' } })
      : json({ total_count: 21, workflow_runs: [newer] }),
  });
  const output = await readAttention({ prNumber: number, token: fakeToken, fetchImpl });
  assert.equal(output.source.state, "ok");
  assert.deepEqual(calls.filter(c => c.path === workflows).map(c => c.url.searchParams.get("page")), ["1", "2"]);
  assert.equal(output.rows[0].ci.state, "queued");
  assert.equal(output.rows[0].ci.runId, newer.id);
  assertNoFixtureHost(JSON.stringify(output));
});

test("aborts an unresponsive request within the configured deadline instead of reporting success", async t => {
  forbidGlobalFetch(t);
  const { calls, fetchImpl } = mockRepository({
    workflowReply: () => new Promise(() => {}),
  });
  const output = await readAttention({ prNumber: number, token: fakeToken, fetchImpl, timeoutMs: 30 });
  assert.equal(output.rows[0].ci.state, "unknown");
  assert.notEqual(output.source.state, "ok");
  const timedOut = calls.find(c => c.path === workflows);
  assert.equal(timedOut?.init.signal.aborted, true);
});

test("rejects redirected and transport-failed responses without forwarding credentials or leaking diagnostics", async t => {
  forbidGlobalFetch(t);
  const stderr = [];
  t.mock.method(console, "error", (...args) => { stderr.push(args.join(" ")); });
  for (const firstReply of [
    () => new Response(fakeToken, { status: 302, headers: { location: hostileLink } }),
    () => { throw Error(fakeToken + " " + hostileLink); },
  ]) {
    const { calls, fetchImpl } = mockRepository({ firstReply });
    const result = await readAttention({ prNumber: number, token: fakeToken, fetchImpl });
    assert.equal(calls.length, 1);
    assert.notEqual(result.source.state, "ok");
    assert.ok(!result.rows.some(row => row.ci.state === "green"));
    const rendered = JSON.stringify(result);
    assertNoFixtureHost(rendered);
    assert.ok(!rendered.includes(fakeToken));
  }
  assertNoFixtureHost(stderr.join("\n"));
  assert.ok(!stderr.join("\n").includes(fakeToken));
});

test("CLI help never reads GitHub and CLI failure output never prints the fake token", () => {
  const script = fileURLToPath(new URL("../tools/github-attention.mjs", import.meta.url));
  const preload = "globalThis.fetch = async () => { process.stderr.write('offline fetch called\\n'); " +
    "throw Error(" + JSON.stringify(fakeToken + " " + hostileLink) + "); };";
  const run = (...args) => spawnSync(process.execPath,
    ["--import", "data:text/javascript," + encodeURIComponent(preload), script, ...args],
    { encoding: "utf8", timeout: 5000, env: { ...process.env, GITHUB_TOKEN: fakeToken, GH_TOKEN: fakeToken } });
  const help = run("--help");
  assert.ifError(help.error);
  assert.equal(help.status, 0);
  assert.match(help.stdout, /read only/u);
  assert.doesNotMatch(help.stderr, /offline fetch called/u);
  const failed = run("--pr", String(number));
  assert.ifError(failed.error);
  assert.equal(failed.status, 1);
  assert.match(failed.stderr, /offline fetch called/u);
  assert.ok(!(failed.stdout + failed.stderr).includes(fakeToken));
  assertNoFixtureHost(failed.stdout + failed.stderr);
});
