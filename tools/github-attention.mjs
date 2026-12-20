import { ATTENTION_REPO, readAttention } from "./github-attention-client.mjs";
import { diffAttentionSnapshots, projectAttentionSnapshot, validateAttentionSnapshot } from "./github-attention-history.mjs";
import { loadAttentionState, saveAttentionState } from "./github-attention-state.mjs";
import { summarizeAttentionNext } from "./github-attention-next.mjs";
import { buildAttentionBrief } from "./github-attention-brief.mjs";

const usage = `ReflexCore GitHub attention (read only)
Usage: node tools/github-attention.mjs [--limit N | --pr N] [--next | --changes FILE | --brief FILE] [--json]
  --limit N   Inspect at most N recently updated open PRs (1–12; default 6).
  --pr N      Inspect this exact pull request number, open or closed.
  --next      List up to three next steps from the verified sample; do not write anything.
  --changes FILE  Compare with this explicit local baseline and update it only with verified data.
  --brief FILE    Show changes and next steps from one GitHub sample; update the explicit baseline only if verified.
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
    else if (key === "--next") result.next = true;
    else if (key === "--changes" || key === "--brief") {
      const file = args[++i];
      if (!file || file.startsWith("-") || file.length > 4096 || file.includes("\0")) {
        throw new Error("Invalid state path.");
      }
      if (key === "--changes") result.changes = file;
      else result.brief = file;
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
  if ([result.next, result.changes, result.brief].filter(Boolean).length > 1) {
    throw new Error("Use only one of --next, --changes, or --brief.");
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

function showSampleScope(scope, truncationText = "; more PRs are outside the sample") {
  if (scope.prNumber !== null) console.log(`Scope: PR #${scope.prNumber}.`);
  else console.log(`Scope: up to ${scope.limit} recently updated open PRs${scope.truncated ? truncationText : ""}.`);
}

const nextSteps = {
  "ci-failure": "Inspect the failing Windows runtime run for this PR head.",
  "merge-conflict": "Inspect the conflicts on the PR and decide how to resolve them.",
  "base-behind": "Check the latest base branch and decide whether to update the PR.",
  "merge-blocked": "Check the merge requirements shown on the PR. The reason is not verified here.",
  "merge-hooks": "Check the additional merge requirements shown on the PR.",
  "checks-unstable": "Inspect the PR checks for the current head.",
  "ci-not-green": "Inspect the current Windows runtime conclusion before proceeding.",
  "source-issue": "Refresh the PR in GitHub and verify its current evidence.",
  "ci-missing": "Check whether Windows runtime has run for this exact PR head.",
  "ci-unknown": "Verify the current Windows runtime result in GitHub.",
  "gate-unknown": "Verify the current merge requirements on the PR.",
};

function showNext(digest, standalone = true) {
  const { repo, scope, status, counts, suggestions } = digest;
  if (standalone) {
    console.log(`ReflexCore GitHub next steps | ${repo}`);
    showSampleScope(scope);
  } else console.log("Next steps");

  if (status === "incomplete") {
    console.log("Evidence is incomplete. An unlisted PR or check is not an all-clear.");
  }
  for (const item of suggestions) {
    const step = nextSteps[item.reason] ?? "Verify this PR in GitHub before acting.";
    console.log(`#${item.number} ${item.url}`);
    console.log("  " + step);
  }

  if (!suggestions.length && status !== "incomplete") {
    if (status === "awaiting_ci") console.log("Windows runtime is pending in this sample; no immediate step identified.");
    else if (Object.values(counts).every(count => count === 0)) console.log("No PRs were observed in this scope.");
    else console.log("No actionable step identified in the checked sample.");
  }
  console.log(`In sample: ${counts.actionable} actionable, ${counts.awaitingCi} awaiting CI, ${counts.needsVerification} need verification, ${counts.draft} draft, ${counts.closed} closed.`);
  console.log("Read-only suggestions; not authorization to merge.");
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

function showDelta(outcome, standalone = true) {
  const { repo, scope, delta } = outcome;
  if (standalone) {
    console.log(`ReflexCore GitHub attention changes | ${repo}`);
    showSampleScope(scope, "; more PRs exist");
  } else console.log("Changes");
  const status = delta.status === "unverified" ? ({
    "invalid-baseline": "invalid-state",
    "invalid-chronology": "state-conflict",
    "state-not-saved": "state-not-saved",
  }[delta.reason] ?? "unverified") : delta.status;

  if (status === "invalid-state") {
    console.log("The baseline file is invalid, unreadable, or for a different scope. Not replaced.");
  } else if (status === "state-conflict") {
    console.log("This sample conflicts with the baseline time. The baseline was not changed.");
  } else if (status === "state-not-saved") {
    console.log("The baseline could not be safely updated. No change result was saved.");
  } else if (status === "unverified") {
    console.log("GitHub evidence could not be fully verified. The baseline was not changed.");
  } else if (status === "baseline") {
    console.log("Baseline saved. No comparison yet.");
  } else if (status === "unchanged") {
    console.log("No verified changes in this sample.");
  } else if (status === "changed") {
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

function briefWithoutDelta(reason, previousAsOf = null) {
  return { status: "unverified", reason, previousAsOf, asOf: null,
    newlySampled: [], noLongerSampled: [], changed: [] };
}

function showBrief(output) {
  console.log(`ReflexCore GitHub daily brief | ${output.repo}`);
  showSampleScope(output.scope);
  showDelta(output, false);
  if (output.next) showNext(output.next, false);
  else {
    console.log("Next steps");
    console.log("No current recommendations could be verified.");
  }
}

async function runBrief(options) {
  const repo = ATTENTION_REPO;
  const scope = { prNumber: options.prNumber ?? null, limit: options.limit ?? 6, truncated: false };
  const expectedScope = { repo, prNumber: scope.prNumber, limit: scope.limit };
  function finish(next, delta, status) {
    const output = { repo, scope, next, delta, state: { status } };
    if (options.json) console.log(JSON.stringify(output, null, 2));
    else showBrief(output);
    if (status !== "updated") process.exitCode = 1;
  }

  let loaded, previous;
  try {
    loaded = await loadAttentionState(options.brief);
    previous = loaded.snapshot === null ? null : validateAttentionSnapshot(loaded.snapshot, expectedScope);
  } catch {
    return finish(null, briefWithoutDelta("invalid-baseline"), "invalid-state");
  }

  let brief;
  try {
    // One observed sample feeds the changes, next steps, and the next baseline.
    const result = await readAttention({ prNumber: options.prNumber, limit: options.limit });
    scope.truncated = result.scope.truncated;
    brief = buildAttentionBrief(result, previous, expectedScope, { asOf: new Date().toISOString() });
  } catch {
    return finish(null, briefWithoutDelta("invalid-sample", previous?.asOf), "not-updated");
  }
  if (brief.snapshot === null) return finish(brief.next, brief.delta, "not-updated");

  try {
    await saveAttentionState(loaded, brief.snapshot);
  } catch {
    // The prospective delta is not a recorded daily result until state commits.
    return finish(brief.next, briefWithoutDelta("state-not-saved", previous?.asOf), "state-not-saved");
  }
  return finish(brief.next, brief.delta, "updated");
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
    if (options.brief) return await runBrief(options);
    if (options.changes) return await runChanges(options);
    const result = await readAttention({ prNumber: options.prNumber, limit: options.limit });
    if (options.next) {
      const digest = summarizeAttentionNext(result);
      if (options.json) console.log(JSON.stringify(digest, null, 2));
      else showNext(digest);
    } else if (options.json) console.log(JSON.stringify(result, null, 2));
    else show(result);
    if (result.source.state === "unavailable") process.exitCode = 1;
  } catch {
    // Do not echo request objects, network errors, server bodies or environment values.
    console.error("Could not verify GitHub data for ReflexCore.");
    process.exitCode = 1;
  }
}

await main();
