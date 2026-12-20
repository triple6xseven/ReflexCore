import { ATTENTION_REPO, readAttention } from "./github-attention-client.mjs";
import { diffAttentionSnapshots, projectAttentionSnapshot, validateAttentionSnapshot } from "./github-attention-history.mjs";
import { loadAttentionState, saveAttentionState } from "./github-attention-state.mjs";

const usage = `ReflexCore GitHub attention (read only)
Usage: node tools/github-attention.mjs [--limit N | --pr N] [--changes FILE] [--json]
  --limit N   Inspect at most N recently updated open PRs (1–12; default 6).
  --pr N      Inspect this exact pull request number, open or closed.
  --changes FILE  Compare with this explicit local baseline and update it only with verified data.
  --json      Print machine-readable results.
  --help      Show this help without contacting GitHub.`;

function parseArgs(args) {
  const result = {};
  const seen = new Set();
  for (let i = 0; i < args.length; i++) {
    const key = args[i];
    if (seen.has(key)) throw new Error("Repeated option.");
    seen.add(key);
    if (key === "--help") result.help = true;
    else if (key === "--json") result.json = true;
    else if (key === "--changes") {
      const file = args[++i];
      if (!file || file.startsWith("-") || file.length > 4096 || file.includes("\0")) {
        throw new Error("Invalid state path.");
      }
      result.changes = file;
    } else if (key === "--limit" || key === "--pr") {
      const raw = args[++i];
      const num = Number(raw);
      if (!/^[1-9][0-9]*$/u.test(raw ?? "") || !Number.isSafeInteger(num) ||
          (key === "--limit" && num > 12)) throw new Error("Invalid option value.");
      if (key === "--limit") result.limit = num;
      else result.prNumber = num;
    } else throw new Error("Unknown option.");
  }
  if (result.limit !== undefined && result.prNumber !== undefined) {
    throw new Error("Use either --limit or --pr.");
  }
  return result;
}

const ciText = {
  green: "passed", queued: "queued", in_progress: "running",
  missing: "no associated run found for this head", failure: "not green",
  unknown: "not verified",
};
const gateText = {
  clean: "clean snapshot (not merge authorization)", blocked: "blocked",
  behind: "out of date", dirty: "conflicts", unstable: "unstable",
  has_hooks: "requires checks", closed: "closed", draft: "draft", unknown: "not verified",
};
const rank = row => row.state === "closed" || row.mergeGate?.state === "closed" || row.draft ? 5 :
  row.ci?.state === "failure" ? 0 :
  ["blocked", "dirty", "behind", "has_hooks", "unstable"].includes(row.mergeGate?.state) ? 1 :
  ["unknown", "missing"].includes(row.ci?.state) ? 2 :
  ["queued", "in_progress"].includes(row.ci?.state) ? 3 : 4;

function show(result) {
  console.log(`ReflexCore GitHub attention | ${result.repo}`);
  const { scope, source } = result;
  if (scope.prNumber !== null) console.log(`Scope: PR #${scope.prNumber}.`);
  else console.log(`Scope: up to ${scope.limit} recently updated open PRs${scope.truncated ? "; more PRs exist" : ""}.`);
  if (source.state !== "ok") {
    console.log("Some GitHub evidence could not be verified. Do not treat unknown or missing evidence as green.");
    const issues = new Map();
    for (const issue of source.issues) {
      if (/^[a-z0-9_-]+$/u.test(issue?.code ?? "")) issues.set(issue.code, (issues.get(issue.code) ?? 0) + 1);
    }
    for (const [code, count] of issues) console.log(`  ${code}: ${count}`);
  }
  if (!result.rows.length) {
    console.log(source.state === "ok" ? "No open pull requests in this scope." : "No verified PR data in this scope.");
    return;
  }
  for (const row of result.rows.slice().sort((a, b) => rank(a) - rank(b))) {
    const ci = row.ci ?? {};
    const gate = row.mergeGate ?? {};
    const head = row.headSha ? row.headSha.slice(0, 8) : "unverified";
    console.log(`#${row.number} ${row.url} | head ${head}`);
    const status = Object.hasOwn(ciText, ci.state) ? ciText[ci.state] : "not verified";
    const conclusion = typeof ci.conclusion === "string" && /^[a-z0-9_-]+$/u.test(ci.conclusion)
      ? ` (${ci.conclusion})` : "";
    console.log(`  Windows runtime: ${status}${conclusion}${ci.url ? ` | ${ci.url}` : ""}`);
    const gateStatus = Object.hasOwn(gateText, gate.state) ? gateText[gate.state] : "not verified";
    console.log(`  Merge gate: ${row.draft ? "draft" : gateStatus}`);
  }
}

const deltaLabels = {
  headSha: "head", draft: "draft", "ci.state": "Windows runtime", "ci.runId": "CI run",
  "ci.attempt": "CI attempt", "ci.conclusion": "CI conclusion",
  "mergeGate.state": "merge gate", "mergeGate.ready": "clean gate snapshot",
};
function deltaValue(row, field) {
  switch (field) {
    case "headSha": return row.headSha.slice(0, 8);
    case "draft": return row.draft === null ? "unknown" : row.draft ? "yes" : "no";
    case "ci.state": return ciText[row.ci.state];
    case "ci.runId": return row.ci.runId ?? "none";
    case "ci.attempt": return row.ci.attempt ?? "none";
    case "ci.conclusion": return row.ci.conclusion ?? "none";
    case "mergeGate.state": return gateText[row.mergeGate.state];
    case "mergeGate.ready": return row.mergeGate.ready ? "yes" : "no";
    default: return "unknown";
  }
}

function showDelta(outcome) {
  const { repo, scope, delta } = outcome;
  console.log(`ReflexCore GitHub attention changes | ${repo}`);
  if (scope.prNumber !== null) console.log(`Scope: PR #${scope.prNumber}.`);
  else console.log(`Scope: up to ${scope.limit} recently updated open PRs${scope.truncated ? "; more PRs exist" : ""}.`);

  if (delta.status === "invalid-state") {
    console.log("The baseline file is invalid, unreadable, or for a different scope. Not replaced.");
  } else if (delta.status === "state-conflict") {
    console.log("This sample conflicts with the baseline time. The baseline was not changed.");
  } else if (delta.status === "state-not-saved") {
    console.log("The baseline could not be safely updated. No change result was saved.");
  } else if (delta.status === "unverified") {
    console.log("GitHub evidence could not be fully verified. The baseline was not changed.");
  } else if (delta.status === "baseline") {
    console.log("Baseline saved. No comparison yet.");
  } else if (delta.status === "unchanged") {
    console.log("No verified changes in this sample.");
  } else if (delta.status === "changed") {
    const pr = row => `#${row.number} https://github.com/${repo}/pull/${row.number}`;
    for (const row of delta.newlySampled) console.log(`${pr(row)} | newly sampled`);
    for (const row of delta.noLongerSampled) console.log(`${pr(row)} | no longer sampled (not proof of closure)`);
    for (const row of delta.changed) {
      console.log(pr(row));
      for (const field of row.fields) {
        console.log(`  ${deltaLabels[field]}: ${deltaValue(row.before, field)} → ${deltaValue(row.after, field)}`);
      }
    }
  }
}

async function runChanges(options) {
  const repo = ATTENTION_REPO;
  const scope = { prNumber: options.prNumber ?? null, limit: options.limit ?? 6, truncated: false };
  const expectedScope = { repo, prNumber: scope.prNumber, limit: scope.limit };
  function finish(delta, source) {
    const output = { repo, scope, delta, ...(source ? { source } : {}) };
    if (options.json) console.log(JSON.stringify(output, null, 2));
    else showDelta(output);
    if (!["baseline", "changed", "unchanged"].includes(delta.status)) process.exitCode = 1;
  }

  let loaded, previous;
  try {
    loaded = await loadAttentionState(options.changes);
    previous = loaded.snapshot === null ? null : validateAttentionSnapshot(loaded.snapshot, expectedScope);
  } catch {
    return finish({ status: "invalid-state" });
  }

  const result = await readAttention({ prNumber: options.prNumber, limit: options.limit });
  scope.truncated = result.scope.truncated;
  let latest;
  try {
    latest = projectAttentionSnapshot(result, expectedScope, { asOf: new Date().toISOString() });
  } catch {
    return finish({ status: "unverified" }, { state: "partial", issues: [{ code: "invalid-report" }] });
  }
  if (latest === null) return finish({ status: "unverified" }, result.source);

  let delta;
  try {
    delta = diffAttentionSnapshots(previous, latest);
  } catch {
    return finish({ status: "state-conflict" });
  }
  try {
    await saveAttentionState(loaded, latest);
  } catch {
    return finish({ status: "state-not-saved" });
  }
  return finish(delta);
}

async function main() {
  let options;
  try {
    options = parseArgs(process.argv.slice(2));
  } catch {
    console.error(usage);
    process.exitCode = 2;
    return;
  }
  if (options.help) {
    console.log(usage);
    return;
  }
  try {
    if (options.changes) return await runChanges(options);
    const result = await readAttention({ prNumber: options.prNumber, limit: options.limit });
    if (options.json) console.log(JSON.stringify(result, null, 2));
    else show(result);
    if (result.source.state === "unavailable") process.exitCode = 1;
  } catch {
    // Do not echo request objects, network errors, server bodies or environment values.
    console.error("Could not verify GitHub data for ReflexCore.");
    process.exitCode = 1;
  }
}

await main();
