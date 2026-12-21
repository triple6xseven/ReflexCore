// Run the real CLI with the network replaced before any application code loads.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, realpath, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("../../tools/github-attention.mjs", import.meta.url));
const preload = new URL("./github-attention-preload.mjs", import.meta.url).href;
export const marker = "ghp_" + "Z".repeat(36);
export const unrelatedLink = "https://not-github.invalid/test-only";
export const head = "7".repeat(40);

// Any appearance of the fixture host is a leak, even without the original scheme or path.
export function assertNoFixtureHost(output) {
  assert.doesNotMatch(output, /not-github\.invalid/iu);
}

export async function sandbox(t) {
  const path = await mkdtemp(join(await realpath(tmpdir()), "reflex-attention-"));
  t.after(() => rm(path, { recursive: true, force: true }));
  return path;
}

export function item(overrides = {}) {
  return { n: 271, head, gate: "clean", status: "completed", conclusion: "success", attempt: 1, ...overrides };
}

export function runCli(args, { pulls = [item()], ...options } = {}) {
  const fixture = JSON.stringify({ pulls, marker, unrelatedLink, ...options });
  const result = spawnSync(process.execPath, ["--import", preload, script, ...args], {
    encoding: "utf8", timeout: 5000,
    env: { ...process.env, GH_TOKEN: marker, NODE_OPTIONS: "", REFLEX_TEST_PULLS: fixture },
  });
  assert.ifError(result.error);
  assert.ok(!(result.stdout + result.stderr).includes(marker));
  assertNoFixtureHost(result.stdout + result.stderr);
  return {
    ...result,
    gets: [...result.stderr.matchAll(/^fixture GET (.+)$/gmu)].map(match => match[1]),
    publishes: [...result.stderr.matchAll(/^fixture PUBLISH (.+)$/gmu)].map(match => match[1]),
    json: args.includes("--json") && result.stdout.trim() ? JSON.parse(result.stdout) : null,
  };
}
