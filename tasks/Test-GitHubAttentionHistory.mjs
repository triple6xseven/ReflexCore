// Offline fixture tests for the explicit --changes FILE mode.
import assert from "node:assert/strict";
import { head, item, marker, runCli, sandbox, unrelatedLink } from "./fixtures/github-attention-cli.mjs";
import { link as hardLink, mkdir, readFile, readdir, stat, symlink, writeFile } from "node:fs/promises";
import { join } from "node:path";
import test from "node:test";
import { diffAttentionSnapshots, projectAttentionSnapshot, validateAttentionSnapshot }
  from "../tools/github-attention-history.mjs";
import { loadAttentionState, saveAttentionState } from "../tools/github-attention-state.mjs";

const repo = "triple6xseven/ReflexCore";
const scope = { repo, limit: 6, prNumber: null };
const nextHead = "8".repeat(40);
const origin = "https://github.com/" + repo;
const stamp = "2026-12-20T13:01:00Z";
const later = "2026-12-20T13:02:00Z";

function row(number, overrides = {}) {
  return {
    number, url: unrelatedLink, headSha: head, draft: false,
    ci: { state: "green", runId: 70100 + number, attempt: 1, url: unrelatedLink, conclusion: "success" },
    mergeGate: { state: "clean", ready: true },
    title: marker, rawResponse: { authorization: marker, note: unrelatedLink },
    ...overrides,
  };
}
function report(rows, { source = { state: "ok", issues: [] }, truncated = false, ...rest } = {}) {
  return { repo, scope: { limit: 6, prNumber: null, truncated }, source, rows, ...rest };
}
const project = (rows, asOf = stamp) => projectAttentionSnapshot(report(rows), scope, { asOf });

test("first sample establishes a baseline; equal observations at different times are unchanged", () => {
  const snapshot = project([row(271), row(272)]);
  const baseline = diffAttentionSnapshots(null, snapshot);
  assert.equal(baseline.status, "baseline");
  assert.equal(baseline.previousAsOf, null);
  const second = project([row(272), row(271)], later);
  const repeat = diffAttentionSnapshots(snapshot, second);
  assert.equal(repeat.status, "unchanged");
  assert.deepEqual(repeat.changed, []);
  assert.deepEqual(repeat.newlySampled, []);
  assert.deepEqual(repeat.noLongerSampled, []);
});

test("deltas separate exact rerun, head replacement, and draft/merge-gate changes", () => {
  const before = project([row(271), row(272), row(273)]);
  const after = project([
    row(271, { ci: { ...row(271).ci, state: "queued", attempt: 2, conclusion: null } }),
    row(272, { headSha: nextHead }),
    row(273, { draft: true, mergeGate: { state: "draft", ready: false } }),
  ], later);
  const delta = diffAttentionSnapshots(before, after);
  assert.equal(delta.status, "changed");
  assert.equal(delta.changed.length, 3);
  const by = new Map(delta.changed.map(change => [change.number, change]));
  assert.equal(by.get(271).before.headSha, by.get(271).after.headSha);
  assert.equal(by.get(271).after.ci.attempt, 2);
  assert.equal(by.get(271).after.ci.state, "queued");
  assert.equal(by.get(272).after.headSha, nextHead);
  assert.equal(by.get(273).after.draft, true);
  assert.equal(by.get(273).after.mergeGate.ready, false);
  assert.ok(delta.changed.every(change => change.fields.length > 0));
});

test("sample membership distinguishes newly sampled from no longer sampled without a closure claim", () => {
  const delta = diffAttentionSnapshots(project([row(271), row(272)]), project([row(271), row(273)], later));
  assert.equal(delta.status, "changed");
  assert.deepEqual(delta.newlySampled.map(item => item.number), [273]);
  assert.deepEqual(delta.noLongerSampled.map(item => item.number), [272]);
  assert.equal(delta.noLongerSampled[0].mergeGate.state, "clean");
  assert.deepEqual(delta.changed, []);
});

test("snapshot stores only bounded operational fields and rejects mismatched schema and scope", () => {
  const snapshot = project([row(271)]);
  const encoded = JSON.stringify(snapshot);
  assert.ok(encoded.length < 4096);
  assert.ok(!encoded.includes(marker) && !encoded.includes(unrelatedLink));
  assert.doesNotMatch(encoded, /title|url|authorization|rawResponse/u);
  assert.deepEqual(validateAttentionSnapshot(snapshot, scope), snapshot);
  assert.throws(() => validateAttentionSnapshot({ ...snapshot, version: 99 }, scope));
  assert.throws(() => validateAttentionSnapshot({ ...snapshot, rawResponse: marker }, scope));
  assert.throws(() => validateAttentionSnapshot(snapshot, { ...scope, limit: 5 }));
  assert.throws(() => validateAttentionSnapshot(snapshot, { ...scope, prNumber: 271 }));
  assert.throws(() => validateAttentionSnapshot(snapshot, { ...scope, repo: "unrelated/Repo" }));
  assert.throws(() => project(Array.from({ length: 7 }, (_, index) => row(271 + index))));
});

test("known intentional top-N truncation is not a partial source or evidence of merge/closure", () => {
  const bounded = Array.from({ length: scope.limit }, (_, index) => row(271 + index));
  const sampled = projectAttentionSnapshot(report(bounded, { truncated: true }), scope, { asOf: stamp });
  assert.equal(sampled?.pulls.length, scope.limit);
  assert.throws(() => projectAttentionSnapshot(report([row(271)], { truncated: true }), scope, { asOf: stamp }));
  for (const state of ["partial", "unavailable"]) {
    assert.equal(projectAttentionSnapshot(report([row(271)], {
      truncated: true, source: { state, issues: [{ code: "fixture-failure" }] },
    }), scope, { asOf: stamp }), null);
  }
});

function cli(path, settings = {}, scopeArgs = ["--pr", "271"]) {
  const { numbers = [271], state = "completed", readFailure, ...rest } = settings;
  const pulls = numbers.map(n => item({ n, status: state, conclusion: state === "completed" ? "success" : null, ...rest }));
  return runCli([...scopeArgs, "--changes", path, "--json"], { pulls, readFailure });
}

test("actual CLI establishes, reuses, and updates the exact-PR baseline without storing links or secrets", async t => {
  const path = join(await sandbox(t), "baseline.json");
  const baseline = cli(path);
  assert.equal(baseline.status, 0);
  assert.equal(baseline.json.delta.status, "baseline");
  assert.match(baseline.stderr, /fixture GET/u);
  const saved = await readFile(path, "utf8");
  assert.ok(!saved.includes(marker) && !saved.includes(unrelatedLink) && !saved.includes(origin));
  assert.equal(JSON.parse(saved).pulls[0].headSha, head);
  if (process.platform !== "win32") assert.equal((await stat(path)).mode & 0o077, 0);
  const repeat = cli(path);
  assert.equal(repeat.status, 0);
  assert.equal(repeat.json.delta.status, "unchanged");
  const changed = cli(path, { state: "queued", attempt: 2 });
  assert.equal(changed.status, 0);
  assert.equal(changed.json.delta.status, "changed");
  assert.equal(changed.json.delta.changed[0].after.ci.attempt, 2);
  const newHead = cli(path, { head: nextHead, state: "queued", attempt: 2, draft: true });
  assert.equal(newHead.status, 0);
  assert.equal(newHead.json.delta.status, "changed");
  assert.equal(newHead.json.delta.changed[0].after.headSha, nextHead);
  assert.equal(newHead.json.delta.changed[0].after.draft, true);
});

test("actual CLI preserves all prior bytes on partial or unavailable evidence", async t => {
  const path = join(await sandbox(t), "baseline.json");
  assert.equal(cli(path).status, 0);
  const old = await readFile(path);
  for (const settings of [{ runFailure: true }, { readFailure: true }]) {
    const incomplete = cli(path, settings);
    assert.equal(incomplete.status, 1);
    assert.equal(incomplete.json.delta.status, "unverified");
    assert.doesNotMatch(incomplete.stdout + incomplete.stderr, /unchanged|no changes/u);
    assert.ok(!(incomplete.stdout + incomplete.stderr).includes(marker));
    assert.deepEqual(await readFile(path), old);
  }
});

test("bounded open-list CLI emits new/left sample membership and never labels the left PR closed", async t => {
  const path = join(await sandbox(t), "sample.json");
  const opts = ["--limit", "2"];
  const first = cli(path, { numbers: [271, 272, 274] }, opts);
  assert.equal(first.status, 0);
  assert.equal(first.json.delta.status, "baseline");
  const second = cli(path, { numbers: [271, 273, 274] }, opts);
  assert.equal(second.status, 0);
  assert.equal(second.json.delta.status, "changed");
  assert.deepEqual(second.json.delta.newlySampled.map(item => item.number), [273]);
  assert.deepEqual(second.json.delta.noLongerSampled.map(item => item.number), [272]);
  assert.equal(second.json.delta.noLongerSampled[0].mergeGate.state, "clean");
  assert.equal(second.json.delta.changed.length, 0);
});

test("invalid or wrong-scope state fails before HTTP and preserves prior bytes", async t => {
  const path = join(await sandbox(t), "baseline.json");
  assert.equal(cli(path).status, 0);
  const old = await readFile(path);
  const wrong = cli(path, {}, ["--pr", "272"]);
  assert.equal(wrong.status, 1);
  assert.equal(wrong.json.delta.status, "invalid-state");
  assert.doesNotMatch(wrong.stderr, /fixture GET/u);
  assert.deepEqual(await readFile(path), old);
  const damaged = Buffer.from('{"version":99,"untrusted":"' + marker + '"}');
  await writeFile(path, damaged);
  const invalid = cli(path);
  assert.equal(invalid.status, 1);
  assert.equal(invalid.json.delta.status, "invalid-state");
  assert.doesNotMatch(invalid.stderr, /fixture GET/u);
  assert.ok(!(invalid.stdout + invalid.stderr).includes(marker));
  assert.deepEqual(await readFile(path), damaged);
});

test("reject nonregular, aliased and oversized paths before reading GitHub", async t => {
  const dir = await sandbox(t);
  const directory = join(dir, "directory.json");
  const target = join(directory, "target.json");
  const link = join(dir, "linked");
  const shared = join(dir, "shared.json");
  const giant = join(dir, "giant.json");
  await mkdir(directory);
  assert.equal(cli(target).status, 0);
  const original = await readFile(target);
  // A junction exercises directory redirection on Windows without requiring elevation.
  const windows = process.platform === "win32";
  await symlink(windows ? directory : target, link, windows ? "junction" : "file");
  await writeFile(shared, original);
  await hardLink(shared, join(dir, "alias.json"));
  await writeFile(giant, " ".repeat(128 * 1024 + 1));
  for (const path of [directory, windows ? join(link, "target.json") : link, giant, shared]) {
    const result = cli(path);
    assert.equal(result.status, 1);
    assert.equal(result.json.delta.status, "invalid-state");
    assert.doesNotMatch(result.stderr, /fixture GET/u);
    assert.ok(!(result.stdout + result.stderr).includes(marker));
  }
  assert.deepEqual(await readFile(target), original);
  assert.deepEqual(await readFile(shared), original);
  assert.equal((await readFile(giant)).length, 128 * 1024 + 1);
});

test("a caller may not overwrite state that appeared or changed after its receipt", async t => {
  const path = join(await sandbox(t), "race.json");
  const originallyAbsent = await loadAttentionState(path);
  const external = Buffer.from(JSON.stringify(project([row(271)])));
  const proposed = project([row(272)], later);
  await writeFile(path, external);
  await assert.rejects(saveAttentionState(originallyAbsent, proposed));
  assert.deepEqual(await readFile(path), external);

  const old = await loadAttentionState(path);
  await writeFile(path, external.toString() + "\n");
  await assert.rejects(saveAttentionState(old, proposed));
  assert.deepEqual(await readFile(path), Buffer.concat([external, Buffer.from("\n")]));
});


test("cooperating snapshot writers cannot both replace an identical prior", async t => {
  const dir = await sandbox(t), path = join(dir, "shared.json");
  const baseline = project([row(271)]);
  await saveAttentionState(await loadAttentionState(path), baseline);
  const receipts = await Promise.all([loadAttentionState(path), loadAttentionState(path)]);
  const proposals = [project([row(272)], later), project([row(273)], later)];
  const results = await Promise.allSettled(receipts.map((receipt, i) => saveAttentionState(receipt, proposals[i])));
  assert.equal(results.filter(result => result.status === "fulfilled").length, 1);
  const winner = results.findIndex(result => result.status === "fulfilled");
  assert.deepEqual(JSON.parse(await readFile(path, "utf8")), proposals[winner]);
  assert.deepEqual(await readdir(dir), ["shared.json"]);
});

test("a link in the state parent path cannot redirect the CLI", async t => {
  const dir = await sandbox(t), owned = join(dir, "owned"), redirect = join(dir, "redirect");
  await mkdir(owned);
  await symlink(owned, redirect, process.platform === "win32" ? "junction" : "dir");
  await assert.rejects(loadAttentionState(join(redirect, "state.json")));
  assert.deepEqual(await readdir(owned), []);
});
