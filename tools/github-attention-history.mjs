// The history contains only normalized observations from the configured reader.
// It has no network or disk side effects, and never saves input URLs or free text.
const version = 1;
const maxPulls = 12;
const ciStates = new Set(["green", "queued", "in_progress", "missing", "failure", "unknown"]);
const nonSuccess = new Set([
  "action_required", "cancelled", "failure", "neutral", "skipped", "stale", "startup_failure", "timed_out",
]);
const gateStates = new Set(["clean", "blocked", "behind", "dirty", "unstable", "has_hooks", "unknown", "closed", "draft"]);
const scopeFields = ["repo", "limit", "prNumber"];
const pullFields = ["number", "headSha", "draft", "ci", "mergeGate"];
const ciFields = ["state", "runId", "attempt", "conclusion"];
const gateFields = ["state", "ready"];
const changedFields = [
  ["headSha"], ["draft"], ...ciFields.map(key => ["ci", key]), ...gateFields.map(key => ["mergeGate", key]),
];

const record = value => value !== null && typeof value === "object" && !Array.isArray(value);
const id = value => Number.isSafeInteger(value) && value > 0;
const keys = (value, fields) => record(value) && Object.keys(value).length === fields.length &&
  fields.every(key => Object.hasOwn(value, key));

function scopeOf(value, strict = false) {
  if (!record(value) || (strict && !keys(value, scopeFields))) throw new TypeError("Invalid attention scope");
  const { repo, limit, prNumber } = value;
  if (typeof repo !== "string" ||
      !/^[a-z0-9](?:[a-z0-9-]{0,37}[a-z0-9])?\/[a-z0-9_.-]{1,100}$/iu.test(repo) ||
      [".", ".."].includes(repo.split("/")[1]) ||
      !Number.isInteger(limit) || limit < 1 || limit > maxPulls || (prNumber !== null && !id(prNumber))) {
    throw new TypeError("Invalid attention scope");
  }
  return { repo: repo.toLowerCase(), limit, prNumber };
}

function requireScope(actual, expected) {
  if (scopeFields.some(key => actual[key] !== expected[key])) {
    throw new TypeError("Attention snapshot belongs to another scope");
  }
}

function timeOf(asOf) {
  if (typeof asOf !== "string" || !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?Z$/u.test(asOf)) {
    throw new TypeError("Invalid attention sample time");
  }
  const time = new Date(asOf);
  if (!Number.isFinite(time.getTime()) || time.toISOString().slice(0, 19) !== asOf.slice(0, 19)) {
    throw new TypeError("Invalid attention sample time");
  }
  return time.toISOString();
}

function pullOf(value, strict) {
  if (!record(value) || (strict && !keys(value, pullFields))) throw new TypeError("Invalid attention pull");
  const { number, headSha, draft, ci, mergeGate } = value;
  if (!id(number) || typeof headSha !== "string" || !/^[a-f0-9]{40}$/iu.test(headSha) ||
      (draft !== null && typeof draft !== "boolean") || !record(ci) || !record(mergeGate) ||
      (strict && (!keys(ci, ciFields) || !keys(mergeGate, gateFields)))) {
    throw new TypeError("Invalid attention pull evidence");
  }
  const { state, runId, attempt, conclusion } = ci;
  if (!ciStates.has(state) || (runId !== null && !id(runId)) ||
      (attempt !== null && (!id(attempt) || runId === null)) ||
      (!["missing", "unknown"].includes(state) && runId === null) ||
      (state === "missing" && runId !== null) ||
      (state === "green" ? conclusion !== "success" :
        state === "failure" ? !nonSuccess.has(conclusion) : conclusion !== null)) {
    throw new TypeError("Invalid attention CI evidence");
  }
  if (!gateStates.has(mergeGate.state) || mergeGate.ready !== (mergeGate.state === "clean") ||
      (mergeGate.ready && draft !== false) || (mergeGate.state === "draft" && draft !== true)) {
    throw new TypeError("Invalid attention merge gate evidence");
  }
  return {
    number, headSha: headSha.toLowerCase(), draft,
    ci: { state, runId, attempt, conclusion },
    mergeGate: { state: mergeGate.state, ready: mergeGate.ready },
  };
}

function pullsOf(values, scope, strict) {
  if (!Array.isArray(values) || values.length > scope.limit ||
      (scope.prNumber !== null && values.length !== 1)) throw new TypeError("Invalid attention sample size");
  const pulls = [], numbers = new Set();
  for (const value of values) {
    const row = pullOf(value, strict);
    if (numbers.has(row.number) || (scope.prNumber !== null && row.number !== scope.prNumber)) {
      throw new TypeError("Invalid attention pull identity");
    }
    numbers.add(row.number);
    pulls.push(row);
  }
  return pulls.sort((a, b) => a.number - b.number);
}

// A valid unknown CI state is evidence that can change from day to day. It is
// not the same as a partial/unavailable reader result, which must never advance
// history. A deliberately bounded complete sample may have truncated=true.
export function projectAttentionSnapshot(report, selectedScope, { asOf = report?.asOf } = {}) {
  const scope = scopeOf(selectedScope);
  if (!record(report?.source) || !Array.isArray(report.source.issues) ||
      !["ok", "partial", "unavailable"].includes(report.source.state)) {
    throw new TypeError("Invalid attention source");
  }
  if (report.source.state !== "ok" || report.source.issues.length) return null;
  const reported = scopeOf({ repo: report.repo, limit: report.scope?.limit, prNumber: report.scope?.prNumber });
  requireScope(reported, scope);
  if (typeof report.scope.truncated !== "boolean" || !Array.isArray(report.rows) ||
      (report.scope.truncated && (scope.prNumber !== null || report.rows.length !== scope.limit))) {
    throw new TypeError("Invalid attention sample bound");
  }
  if (report.rows.some(row => row?.sourceIssue != null)) return null;
  return { version, scope, asOf: timeOf(asOf), pulls: pullsOf(report.rows, scope, false) };
}

// Validate loaded JSON against the selected scope before any comparison or write.
export function validateAttentionSnapshot(value, selectedScope) {
  if (!keys(value, ["version", "scope", "asOf", "pulls"]) || value.version !== version) {
    throw new TypeError("Unsupported attention snapshot");
  }
  const scope = scopeOf(value.scope, true);
  requireScope(scope, scopeOf(selectedScope));
  return { version, scope, asOf: timeOf(value.asOf), pulls: pullsOf(value.pulls, scope, true) };
}

const valueAt = (value, path) => path.reduce((entry, key) => entry[key], value);

export function diffAttentionSnapshots(previous, current) {
  const now = validateAttentionSnapshot(current, current?.scope);
  const old = previous === null ? null : validateAttentionSnapshot(previous, now.scope);
  const delta = {
    status: "baseline", previousAsOf: old?.asOf ?? null, asOf: now.asOf,
    newlySampled: [], noLongerSampled: [], changed: [],
  };
  if (!old) return delta;
  if (now.asOf < old.asOf) throw new TypeError("Attention sample predates its baseline");

  const oldByNumber = new Map(old.pulls.map(row => [row.number, row]));
  const nowNumbers = new Set();
  for (const after of now.pulls) {
    nowNumbers.add(after.number);
    const before = oldByNumber.get(after.number);
    if (!before) delta.newlySampled.push(after);
    else {
      const fields = changedFields.filter(path => valueAt(before, path) !== valueAt(after, path))
        .map(path => path.join("."));
      if (fields.length) delta.changed.push({ number: after.number, fields, before, after });
    }
  }
  // A bounded recently-updated sample can lose an open PR to a more recent one.
  // Never interpret disappearance (or appearance) as close/open evidence.
  delta.noLongerSampled = old.pulls.filter(row => !nowNumbers.has(row.number));
  const differs = !!(delta.newlySampled.length || delta.noLongerSampled.length || delta.changed.length);
  if (differs && old.asOf === now.asOf) throw new TypeError("Conflicting attention samples at the same time");
  delta.status = differs ? "changed" : "unchanged";
  return delta;
}
