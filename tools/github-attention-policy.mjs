// Inputs are raw GitHub REST metadata from the configured repository and its
// already-scoped workflow endpoint. No network, remote text or supplied links.
const safeId = value => Number.isSafeInteger(value) && value > 0;
const sha = value => typeof value === "string" && /^[a-f0-9]{40}$/iu.test(value)
  ? value.toLowerCase() : null;
const equal = (value, expected) => typeof value === "string" &&
  value.toLowerCase() === expected.toLowerCase();
const knownNonSuccess = new Set([
  "action_required", "cancelled", "failure", "neutral", "skipped", "stale", "startup_failure", "timed_out",
]);
const waitingStatuses = new Set(["queued", "waiting", "pending", "requested"]);
const knownMergeStates = new Set(["blocked", "behind", "dirty", "unstable", "has_hooks"]);

const emptyCI = state => ({ state, runId: null, attempt: null, url: null, conclusion: null });

function repositoryName(repo) {
  if (typeof repo !== "string" ||
      !/^[a-z0-9](?:[a-z0-9-]{0,37}[a-z0-9])?\/[a-z0-9_.-]{1,100}$/iu.test(repo) ||
      [".", ".."].includes(repo.split("/")[1])) throw new TypeError("Invalid repository scope");
  return repo;
}

function repositoryCompatible(item, repo, repoId) {
  if (item?.full_name != null && !equal(item.full_name, repo)) return false;
  if (item?.id != null && (!safeId(item.id) || (safeId(repoId) && item.id !== repoId))) return false;
  return true;
}

function samePull(entry, pr, repo, repoId) {
  if (entry?.number !== pr.number || !repositoryCompatible(entry.base?.repo, repo, repoId)) return false;
  if (entry.id != null && (!safeId(entry.id) || (safeId(pr.id) && entry.id !== pr.id))) return false;

  const pullURL = "https://api.github.com/repos/" + repo + "/pulls/" + pr.number;
  const repoURL = "https://api.github.com/repos/" + repo;
  if (entry.url != null && !equal(entry.url, pullURL)) return false;
  if (entry.base?.repo?.url != null && !equal(entry.base.repo.url, repoURL)) return false;
  return (safeId(pr.id) && entry.id === pr.id) || equal(entry.url, pullURL) ||
    (safeId(repoId) && entry.base?.repo?.id === repoId) ||
    equal(entry.base?.repo?.url, repoURL) || equal(entry.base?.repo?.full_name, repo);
}

function workflowCompatible(run) {
  const path = ".github/workflows/windows-runtime.yml";
  return (run.name == null || run.name === "Windows runtime") &&
    (run.path == null || (typeof run.path === "string" && run.path.split("@", 1)[0] === path));
}

function sourceRepositoryCompatible(actual, expected) {
  if (actual?.id != null && (!safeId(actual.id) || (safeId(expected?.id) && actual.id !== expected.id))) return false;
  return actual?.full_name == null || expected?.full_name == null || equal(actual.full_name, expected.full_name);
}

function revisionCompatible(actual, expected) {
  if (actual?.ref != null && typeof expected?.ref === "string" && actual.ref !== expected.ref) return false;
  const expectedSha = sha(expected?.sha);
  return actual?.sha == null || !expectedSha || sha(actual.sha) === expectedSha;
}

function timestamp(value) {
  if (typeof value !== "string" || !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?Z$/u.test(value)) return null;
  const time = Date.parse(value);
  return Number.isFinite(time) ? time : null;
}

function exactCI(pr, workflowRuns, repo, repoId, headSha, rootURL) {
  if (!headSha || !Array.isArray(workflowRuns)) return emptyCI("unknown");
  let uncertain = false;
  let unreadableExact = false;
  const exact = [];
  const unattributed = [];
  const order = (a, b) => b.created - a.created || b.run.id - a.run.id || (b.attempt ?? 0) - (a.attempt ?? 0);
  const candidate = run => {
    const created = timestamp(run.created_at);
    if (!safeId(run.id) || created === null || (run.run_attempt != null && !safeId(run.run_attempt))) {
      // No safe order or link can be inferred for this potentially newest run.
      unreadableExact = true;
      return null;
    }
    return { run, created, attempt: run.run_attempt ?? null };
  };
  for (const run of workflowRuns) {
    if (run?.event !== "pull_request") continue;
    const runHead = sha(run.head_sha);
    const entries = Array.isArray(run.pull_requests) ? run.pull_requests : [];
    const same = entries.filter(entry => samePull(entry, pr, repo, repoId));
    if (!same.length) {
      // An exact-head event with missing or ambiguous association is not a
      // confirmed absence. An event proven to concern another PR is unrelated.
      if (runHead === headSha && (!entries.length || entries.some(entry => entry?.number === pr.number))) {
        const possible = candidate(run);
        if (possible) unattributed.push(possible);
      }
      continue;
    }
    if (runHead !== headSha) {
      uncertain = true; // E.g. only successful runs from earlier PR revisions.
      continue;
    }
    if (!workflowCompatible(run) || !repositoryCompatible(run.repository, repo, repoId) ||
        !sourceRepositoryCompatible(run.head_repository, pr.head?.repo) ||
        !revisionCompatible({ ref: run.head_branch }, pr.head) ||
        same.some(entry => !sourceRepositoryCompatible(entry.head?.repo, pr.head?.repo) ||
          !revisionCompatible(entry.head, pr.head) || !revisionCompatible(entry.base, pr.base))) {
      unreadableExact = true;
      continue;
    }
    const proved = candidate(run);
    if (proved) exact.push(proved);
  }
  if (unreadableExact || !exact.length) {
    return emptyCI(unreadableExact || uncertain || unattributed.length ? "unknown" : "missing");
  }
  exact.sort(order);
  const [selected] = exact;
  // Do not call older evidence current while a potentially newer exact-head
  // event lacks a usable PR association. Older orphan events cannot override it.
  if (unattributed.some(possible => order(possible, selected) <= 0)) return emptyCI("unknown");
  const { run, attempt } = selected;
  const conflictingSnapshot = exact.some(peer => peer.created === selected.created && peer.run.id === run.id &&
    peer.attempt === attempt && (peer.run.status !== run.status || peer.run.conclusion !== run.conclusion));
  let state = "unknown";
  let conclusion = null;
  if (!conflictingSnapshot) {
    if (run.status === "in_progress") state = "in_progress";
    else if (waitingStatuses.has(run.status)) state = "queued";
    else if (run.status === "completed" && run.conclusion === "success") {
      state = "green";
      conclusion = "success";
    } else if (run.status === "completed" && knownNonSuccess.has(run.conclusion)) {
      // The exact conclusion distinguishes failure from skipped/cancelled, etc.
      state = "failure";
      conclusion = run.conclusion;
    }
  }
  return { state, runId: run.id, attempt, url: rootURL + "/actions/runs/" + run.id, conclusion };
}

function mergeGate(pr, draft) {
  const unknown = { state: "unknown", ready: false };
  if (pr.state === "closed") return { state: "closed", ready: false };
  if (pr.state !== "open") return unknown;
  if (draft === true) return { state: "draft", ready: false };
  if (pr.mergeable_state === "clean" && pr.mergeable === true && draft === false) {
    return { state: "clean", ready: true };
  }
  if (knownMergeStates.has(pr.mergeable_state)) return { state: pr.mergeable_state, ready: false };
  return unknown;
}

export function summarizePull(pr, workflowRuns, { repo } = {}) {
  const scopedRepo = repositoryName(repo);
  if (!safeId(pr?.number) || !repositoryCompatible(pr.base?.repo, scopedRepo, null)) {
    throw new TypeError("Pull request outside verified repository scope");
  }
  const rootURL = "https://github.com/" + scopedRepo;
  const headSha = sha(pr.head?.sha);
  const draft = typeof pr.draft === "boolean" ? pr.draft : null;
  return {
    number: pr.number,
    url: rootURL + "/pull/" + pr.number,
    headSha,
    draft,
    ci: exactCI(pr, workflowRuns, scopedRepo, pr.base?.repo?.id, headSha, rootURL),
    // A snapshot of GitHub's PR gate, not permission to review or to merge.
    mergeGate: mergeGate(pr, draft),
  };
}
