import { readAttention } from "./github-attention-client.mjs";

const usage = `ReflexCore GitHub attention (read only)
Usage: node tools/github-attention.mjs [--limit N | --pr N] [--json]
  --limit N   Inspect at most N recently updated open PRs (1–12; default 6).
  --pr N      Inspect this exact pull request number, open or closed.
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
    else if (key === "--limit" || key === "--pr") {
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
