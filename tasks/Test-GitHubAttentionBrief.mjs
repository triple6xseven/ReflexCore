// Offline --brief integration: native CLI, canned HTTPS GETs and temporary state.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, realpath, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { buildAttentionBrief } from "../tools/github-attention-brief.mjs";

const repo = "triple6xseven/ReflexCore";
const scope = { repo, limit: 6, prNumber: 271 };
const web = "https://github.com/" + repo;
const script = fileURLToPath(new URL("../tools/github-attention.mjs", import.meta.url));
const marker = "ghp_" + "Z".repeat(36);
const unrelatedLink = "https://not-github.invalid/test-only";
const head = "7".repeat(40);
const nextHead = "8".repeat(40);
const stamp = "2026-12-20T13:01:00Z";
const later = "2026-12-20T13:02:00Z";
const oneFetchSequence = ["detail:271", "runtime:271", "detail:271"];

function row(overrides = {}) {
  return {
    number: 271, url: unrelatedLink, headSha: head, draft: false,
    ci: { state: "green", runId: 70100, attempt: 1, url: unrelatedLink, conclusion: "success" },
    mergeGate: { state: "clean", ready: true }, title: marker,
    ...overrides,
  };
}
function report(rows = [row()], source = { state: "ok", issues: [] }) {
  return { repo, scope: { limit: 6, prNumber: 271, truncated: false }, source, rows };
}

test("pure composition keeps current next steps independent of baseline availability or equality", () => {
  const failed = row({ ci: { ...row().ci, state: "failure", conclusion: "failure", attempt: 2 } });
  const first = buildAttentionBrief(report([failed]), null, scope, { asOf: stamp });
  assert.equal(first.delta.status, "baseline");
  assert.equal(first.next.status, "attention");
  assert.equal(first.next.suggestions[0].reason, "ci-failure");
  const repeat = buildAttentionBrief(report([failed]), first.snapshot, scope, { asOf: later });
  assert.equal(repeat.delta.status, "unchanged");
  assert.deepEqual(repeat.next, first.next);
  assert.notEqual(repeat.snapshot.asOf, first.snapshot.asOf);
  assert.ok(!JSON.stringify(repeat.snapshot).includes(unrelatedLink));
});

test("pure composition refuses invalid prior save or chronology without suppressing valid current evidence", () => {
  const baseline = buildAttentionBrief(report(), null, scope, { asOf: later }).snapshot;
  for (const [prior, reason] of [
    [{ ...baseline, version: 99 }, "invalid-baseline"],
    [baseline, "invalid-chronology"],
  ]) {
    const current = buildAttentionBrief(report(), prior, scope, { asOf: stamp });
    assert.equal(current.delta.status, "unverified");
    assert.equal(current.delta.reason, reason);
    assert.equal(current.snapshot, null);
    assert.deepEqual(current.delta.changed, []);
    assert.equal(current.next.counts.quiet, 1);
  }
  assert.throws(() => buildAttentionBrief(report(), baseline, { ...scope, limit: 5 }, { asOf: later }));
});

async function sandbox(t) {
  const path = await mkdtemp(join(tmpdir(), "reflex-attention-brief-"));
  t.after(() => rm(path, { recursive: true, force: true }));
  return realpath(path);
}

function installFetch(settings, fileApi) {
  const api = "https://api.github.com";
  const path = "/repos/triple6xseven/ReflexCore";
  const repo = { id: 85011, name: "ReflexCore", full_name: "triple6xseven/ReflexCore" };
  const makePr = item => ({
    number: item.n, id: 10000 + item.n, state: "open", draft: Boolean(item.draft),
    title: settings.marker, html_url: settings.unrelatedLink, mergeable: true,
    mergeable_state: item.gate, head: { ref: "dot/test-" + item.n, sha: item.head, repo },
    base: { ref: "main", sha: "1".repeat(40), repo },
  });
  const reply = (value, status = 200) =>
    new Response(JSON.stringify(value), { status, headers: { "content-type": "application/json" } });
  globalThis.fetch = async (input, init) => {
    const uri = new URL(input);
    if (uri.origin !== api || init.method !== "GET" || init.redirect !== "error") throw Error("offline fixture route");
    if (uri.pathname === path + "/pulls") {
      process.stderr.write("BRIEF_GET list\n");
      return reply(settings.pulls.map(makePr));
    }
    const match = new RegExp("^" + path + "/pulls/(\\d+)$", "u").exec(uri.pathname);
    if (match) {
      const item = settings.pulls.find(candidate => candidate.n === Number(match[1]));
      if (!item) throw Error("unknown mock PR identity");
      process.stderr.write("BRIEF_GET detail:" + item.n + "\n");
      return settings.readFailure ? reply({ message: settings.marker }, 500) : reply(makePr(item));
    }
    if (uri.pathname === path + "/actions/workflows/windows-runtime.yml/runs") {
      const item = settings.pulls.find(candidate => candidate.head === uri.searchParams.get("head_sha"));
      if (!item || uri.searchParams.get("event") !== "pull_request") throw Error("unexpected mock runtime query");
      process.stderr.write("BRIEF_GET runtime:" + item.n + "\n");
      if (settings.racingBytes !== undefined) await fileApi.writeFile(settings.statePath, settings.racingBytes);
      if (item.runFailure) return reply({ message: settings.marker }, 500);
      const pr = makePr(item);
      return reply({ total_count: 1, workflow_runs: [{
        id: 70100 + item.n, name: "Windows runtime", path: ".github/workflows/windows-runtime.yml",
        event: "pull_request", status: item.status, conclusion: item.conclusion,
        created_at: "2026-12-20T12:53:00Z", run_attempt: item.attempt, head_sha: item.head,
        head_branch: pr.head.ref, head_repository: repo, repository: repo, html_url: settings.unrelatedLink,
        pull_requests: [{ number: pr.number, id: pr.id, head: pr.head, base: pr.base }],
      }] });
    }
    throw Error("offline fixture unexpected API path");
  };
}

function observeStatePublish(fileApi, statePath) {
  for (const name of ["link", "rename"]) {
    const original = fileApi[name];
    fileApi[name] = async (from, to, ...args) => {
      const result = await original(from, to, ...args);
      if (to === statePath) process.stderr.write("BRIEF_PUBLISH " + name + "\n");
      return result;
    };
  }
}

function item(overrides = {}) {
  return { n: 271, head, gate: "clean", status: "completed", conclusion: "success", attempt: 1, ...overrides };
}
function cli(path, { pulls = [item()], scopeArgs = ["--pr", "271"], flags = ["--brief", path, "--json"],
  ...settings } = {}) {
  const conf = { statePath: path, pulls, marker, unrelatedLink, ...settings };
  const preload = "import fileApi from 'node:fs/promises'; import {syncBuiltinESMExports} from 'node:module';" +
    "(" + observeStatePublish.toString() + ")(fileApi," + JSON.stringify(path) + ");syncBuiltinESMExports();" +
    "(" + installFetch.toString() + ")(" + JSON.stringify(conf) + ",fileApi);";
  const result = spawnSync(process.execPath, ["--import", "data:text/javascript," + encodeURIComponent(preload),
    script, ...scopeArgs, ...flags],
  { encoding: "utf8", timeout: 5000, env: { ...process.env, GH_TOKEN: marker, NODE_OPTIONS: "" } });
  assert.ifError(result.error);
  assert.ok(!(result.stdout + result.stderr).includes(marker));
  assert.ok(!(result.stdout + result.stderr).includes(unrelatedLink));
  return {
    ...result,
    gets: [...result.stderr.matchAll(/^BRIEF_GET (.+)$/gmu)].map(match => match[1]),
    publishes: [...result.stderr.matchAll(/^BRIEF_PUBLISH (.+)$/gmu)].map(match => match[1]),
    json: flags.includes("--json") && result.stdout.trim() ? JSON.parse(result.stdout) : null,
  };
}

test("real CLI uses exactly one PR collection and one history publish on every complete brief", async t => {
  const path = join(await sandbox(t), "brief.json");
  const queued = item({ status: "queued", conclusion: null, gate: "blocked" });
  const failed = { ...queued, status: "completed", conclusion: "failure", attempt: 2 };
  for (const [input, delta, next] of [
    [queued, "baseline", "awaiting_ci"],
    [queued, "unchanged", "awaiting_ci"],
    [failed, "changed", "attention"],
    [failed, "unchanged", "attention"],
  ]) {
    const result = cli(path, { pulls: [input] });
    assert.equal(result.status, 0);
    assert.deepEqual(result.gets, oneFetchSequence);
    assert.deepEqual(result.publishes, [delta === "baseline" ? "link" : "rename"]);
    assert.equal(result.json.state.status, "updated");
    assert.equal(result.json.delta.status, delta);
    assert.equal(result.json.next.status, next);
    const persisted = JSON.parse(await readFile(path, "utf8"));
    assert.equal(persisted.pulls.length, 1);
    assert.equal(persisted.pulls[0].ci.attempt, input.attempt);
    assert.ok(!Object.hasOwn(result.json, "snapshot"));
    assert.ok(!result.stdout.includes(path));
    if (input === failed) {
      assert.equal(result.json.next.suggestions[0].reason, "ci-failure");
      assert.equal(result.json.next.suggestions[0].url, web + "/actions/runs/70371");
    } else assert.deepEqual(result.json.next.suggestions, []);
    if (delta === "changed") {
      const change = result.json.delta.changed[0];
      assert.equal(change.before.ci.state, "queued");
      assert.equal(change.after.ci.state, "failure");
    }
  }
});

test("partial real CLI brief retains trustworthy fresh suggestions and every byte of the old baseline", async t => {
  const path = join(await sandbox(t), "sample.json");
  const scopeArgs = ["--limit", "2"];
  const second = item({ n: 272, head: nextHead });
  assert.equal(cli(path, { scopeArgs, pulls: [item(), second] }).status, 0);
  const old = await readFile(path);
  const result = cli(path, { scopeArgs, pulls: [
    item({ conclusion: "failure" }),
    { ...second, gate: "dirty", runFailure: true },
  ] });
  assert.equal(result.status, 1);
  assert.deepEqual(result.gets, ["list", ...oneFetchSequence, "detail:272", "runtime:272", "detail:272"]);
  assert.deepEqual(result.publishes, []);
  assert.equal(result.json.delta.status, "unverified");
  assert.equal(result.json.delta.reason, "source-incomplete");
  assert.equal(result.json.state.status, "not-updated");
  assert.equal(result.json.next.status, "incomplete");
  assert.deepEqual(result.json.next.suggestions.map(({ number, category, reason }) => [number, category, reason]), [
    [271, "actionable", "ci-failure"], [272, "needs_verification", "source-issue"],
  ]);
  assert.deepEqual(await readFile(path), old);
});

test("conflicting flags and invalid prior state stop before remote fetch or state publishing", async t => {
  const path = join(await sandbox(t), "owned-state.json");
  const malformed = Buffer.from('{"version":99,"untrusted":"' + marker + '"}');
  await writeFile(path, malformed);
  for (const flags of [
    ["--brief", path, "--next", "--json"],
    ["--changes", path, "--brief", path, "--json"],
  ]) {
    const incompatible = cli(path, { flags });
    assert.equal(incompatible.status, 2);
    assert.deepEqual(incompatible.gets, []);
    assert.deepEqual(incompatible.publishes, []);
  }
  const invalid = cli(path);
  assert.equal(invalid.status, 1);
  assert.deepEqual(invalid.gets, []);
  assert.deepEqual(invalid.publishes, []);
  assert.equal(invalid.json.state.status, "invalid-state");
  assert.equal(invalid.json.delta.status, "unverified");
  assert.equal(invalid.json.delta.reason, "invalid-baseline");
  assert.equal(invalid.json.next, null);
  assert.deepEqual(await readFile(path), malformed);
});

test("reserved chronology and competing file writer statuses never report a committed delta", async t => {
  const path = join(await sandbox(t), "brief.json");
  assert.equal(cli(path).status, 0);
  const valid = await readFile(path, "utf8");
  const future = JSON.stringify({ ...JSON.parse(valid), asOf: "2099-01-01T00:00:00.000Z" });
  await writeFile(path, future);
  const outdated = cli(path, { pulls: [item({ conclusion: "failure" })] });
  assert.equal(outdated.status, 1);
  assert.deepEqual(outdated.gets, oneFetchSequence);
  assert.deepEqual(outdated.publishes, []);
  assert.equal(outdated.json.state.status, "not-updated");
  assert.equal(outdated.json.delta.status, "unverified");
  assert.equal(outdated.json.delta.reason, "invalid-chronology");
  assert.equal(await readFile(path, "utf8"), future);

  await writeFile(path, valid);
  const competing = valid + "\n";
  const race = cli(path, { pulls: [item({ conclusion: "failure" })], racingBytes: competing });
  assert.equal(race.status, 1);
  assert.deepEqual(race.gets, oneFetchSequence);
  assert.deepEqual(race.publishes, []);
  assert.equal(race.json.state.status, "state-not-saved");
  assert.equal(race.json.delta.status, "unverified");
  assert.deepEqual(race.json.delta.changed, []);
  assert.equal(race.json.next.suggestions[0].reason, "ci-failure");
  assert.equal(await readFile(path, "utf8"), competing);
});

test("human CLI separates an unchanged record from a current unresolved action", async t => {
  const path = join(await sandbox(t), "brief.json");
  const failed = item({ conclusion: "failure" });
  assert.equal(cli(path, { pulls: [failed] }).status, 0);
  const receipt = cli(path, { pulls: [failed], flags: ["--brief", path] });
  assert.equal(receipt.status, 0);
  assert.deepEqual(receipt.gets, oneFetchSequence);
  assert.deepEqual(receipt.publishes, ["rename"]);
  assert.match(receipt.stdout, /No verified changes in this sample\./u);
  assert.match(receipt.stdout, /Inspect the failing Windows runtime run for this PR head\./u);
  assert.doesNotMatch(receipt.stdout, /No actionable step identified/u);
});
