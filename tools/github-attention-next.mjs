import { ATTENTION_REPO } from "./github-attention-client.mjs";

const maxSuggestions = 3;
const actualFailures = new Set(["failure", "startup_failure", "timed_out"]);
const otherNonGreen = new Set(["action_required", "cancelled", "neutral", "skipped", "stale"]);
const genericGates = new Map([
  ["blocked", "merge-blocked"], ["has_hooks", "merge-hooks"], ["unstable", "checks-unstable"],
]);
const rankedReasons = new Map([
  "merge-conflict", "base-behind", "ci-failure",
  "merge-blocked", "merge-hooks", "checks-unstable", "ci-not-green",
  "source-issue", "ci-missing", "ci-unknown", "gate-unknown",
].map((reason, index) => [reason, index]));

const id = value => Number.isSafeInteger(value) && value > 0;
const record = value => value !== null && typeof value === "object" && !Array.isArray(value);
const sha = value => typeof value === "string" && /^[a-f0-9]{40}$/iu.test(value);
const rootURL = "https://github.com/" + ATTENTION_REPO;

function evidenceOf(ci) {
  if (!record(ci)) return "unknown";
  const { runId, state, conclusion } = ci;
  if (state === "missing" && runId === null && conclusion === null) return "missing";
  if (!id(runId)) return "unknown";
  if (state === "green" && conclusion === "success") return "green";
  if (state === "failure" && actualFailures.has(conclusion)) return "failure";
  if (state === "failure" && otherNonGreen.has(conclusion)) return "not_green";
  if ((state === "queued" || state === "in_progress") && conclusion === null) return "awaiting";
  return "unknown";
}

function countGate(gate) {
  if (!record(gate) || gate.ready !== (gate.state === "clean")) return "unknown";
  return gate.state;
}

function classify(row, rowSourceIssue) {
  const { number } = row;
  const prURL = rootURL + "/pull/" + number;
  const suggestion = (count, category, reason, url = prURL) => [count, { number, category, reason, url }];
  const active = (reason, url) => suggestion("actionable", "actionable", reason, url);
  const verify = reason => suggestion("needsVerification", "needs_verification", reason);
  // A stale or incomplete row never authorizes a concrete follow-up as if its
  // predicates were still current, even if a stale field looks like a failure.
  if (rowSourceIssue || !sha(row.headSha) || (row.draft !== true && row.draft !== false)) return verify("source-issue");

  const gate = countGate(row.mergeGate);
  if (gate === "closed") return ["closed", null];
  if (row.draft === true) return ["draft", null];

  const ci = evidenceOf(row.ci);
  if (gate === "dirty") return active("merge-conflict");
  if (gate === "behind") return active("base-behind");
  if (ci === "failure") return active("ci-failure", rootURL + "/actions/runs/" + row.ci.runId);
  // A generic blocked badge can be explained entirely by an unfinished CI job.
  // Never infer that approval is missing or that any particular actor can merge.
  if (genericGates.has(gate) && !(gate === "blocked" && ci === "awaiting")) {
    return active(genericGates.get(gate));
  }
  if (ci === "not_green") return active("ci-not-green", rootURL + "/actions/runs/" + row.ci.runId);
  if (ci === "missing") return verify("ci-missing");
  if (ci === "unknown") return verify("ci-unknown");
  if (gate !== "clean" && !(gate === "blocked" && ci === "awaiting")) return verify("gate-unknown");
  if (ci === "awaiting") return ["awaitingCi", null];
  return ["quiet", null];
}

// Pure ranking of already-sanitized evidence. No network, writes, inferred
// review requirements or permissions. 'quiet' applies only to the sample.
export function summarizeAttentionNext(report) {
  if (!record(report) || typeof report.repo !== "string" ||
      report.repo.toLowerCase() !== ATTENTION_REPO.toLowerCase() || !record(report.scope) ||
      !Array.isArray(report.rows)) throw new TypeError("Invalid attention report");
  const { prNumber, limit, truncated } = report.scope;
  if (!Number.isInteger(limit) || limit < 1 || limit > 12 || typeof truncated !== "boolean" ||
      (prNumber !== null && (!id(prNumber) || truncated || report.rows.length > 1)) ||
      report.rows.length > limit) throw new TypeError("Invalid attention sample");

  const scope = { prNumber, limit, truncated };
  let sourceState = ["ok", "partial", "unavailable"].includes(report.source?.state)
    ? report.source.state : "unavailable";
  const issues = Array.isArray(report.source?.issues) ? report.source.issues : null;
  if (sourceState === "ok" && (!issues || issues.length ||
      (prNumber !== null && report.rows.length !== 1) ||
      (truncated && report.rows.length !== limit))) sourceState = "partial";
  const observedIssues = new Set((issues ?? []).map(issue => issue?.number).filter(id));
  const counts = { actionable: 0, awaitingCi: 0, needsVerification: 0, draft: 0, closed: 0, quiet: 0 };
  const suggestions = [], numbers = new Set();
  for (const row of report.rows) {
    if (!id(row?.number) || numbers.has(row.number) || (prNumber !== null && row.number !== prNumber)) {
      throw new TypeError("Invalid attention PR identity");
    }
    numbers.add(row.number);
    const [count, next] = classify(row,
      sourceState === "unavailable" || row.sourceIssue != null || observedIssues.has(row.number));
    counts[count]++;
    if (row.sourceIssue != null && sourceState === "ok") sourceState = "partial";
    if (next) suggestions.push(next);
  }
  suggestions.sort((a, b) => rankedReasons.get(a.reason) - rankedReasons.get(b.reason) || a.number - b.number);
  const status = sourceState !== "ok" ? "incomplete" : suggestions.length ? "attention" :
    counts.awaitingCi ? "awaiting_ci" : "quiet";
  return { repo: ATTENTION_REPO, scope, sourceState, status, counts, suggestions: suggestions.slice(0, maxSuggestions) };
}
