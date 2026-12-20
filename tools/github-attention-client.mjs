import { summarizePull } from "./github-attention-policy.mjs";

export const ATTENTION_REPO = "triple6xseven/ReflexCore";
const API_ORIGIN = "https://api.github.com";
const API_ROOT = "/repos/" + ATTENTION_REPO;
const WORKFLOW = "/actions/workflows/windows-runtime.yml/runs";
const RUN_PAGE_SIZE = 20;
const MAX_RUN_PAGES = 2;
const MAX_REQUESTS = 49;
const MAX_BODY_BYTES = 4 * 1024 * 1024;
const SHA = /^[0-9a-f]{40}$/iu;
const isNumber = value => Number.isSafeInteger(value) && value > 0;
const isRef = value => typeof value === "string" && value.length > 0 && value.length <= 255 &&
  !/[\u0000-\u0020\u007f]/u.test(value);
const repoIdentity = repo => repo == null ? null : { id: repo.id, full_name: repo.full_name, url: repo.url };
const sameRepository = value => typeof value === "string" &&
  value.toLowerCase() === ATTENTION_REPO.toLowerCase();

class SourceError extends Error {
  constructor(code) {
    super(code);
    this.code = code;
  }
}
function sourceCode(error) {
  return error instanceof SourceError ? error.code : "invalid-response";
}
function safeToken(token) {
  if (token === undefined || token === null || token === "") return null;
  if (typeof token !== "string" || !/^[!-~]{1,512}$/u.test(token)) {
    throw new SourceError("invalid-token");
  }
  return token;
}

async function parseResponse(response) {
  const size = response.headers.get("content-length");
  if (size !== null && Number(size) > MAX_BODY_BYTES) {
    void response.body?.cancel().catch(() => {});
    throw new SourceError("response-too-large");
  }
  if (!response.body?.getReader) throw new SourceError("invalid-response");
  const reader = response.body.getReader(), decoder = new TextDecoder("utf-8", { fatal: true });
  let chars = "", bytes = 0, finished = false;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      bytes += value.byteLength;
      if (bytes > MAX_BODY_BYTES) throw new SourceError("response-too-large");
      chars += decoder.decode(value, { stream: true });
    }
    finished = true;
    return JSON.parse(chars + decoder.decode());
  } catch (error) {
    throw new SourceError(sourceCode(error));
  } finally {
    if (!finished) void reader.cancel().catch(() => {});
    reader.releaseLock();
  }
}

function statusCode(response) {
  if (response.status === 429 || (response.status === 403 &&
      (response.headers.get("x-ratelimit-remaining") === "0" || response.headers.has("retry-after")))) {
    return "rate-limited";
  }
  if (response.status === 401) return "unauthorized";
  if (response.status === 403) return "forbidden";
  if (response.status === 404) return "not-found";
  return "http-error";
}

// Fixed GitHub REST API routes. Never follow Link/Location URLs, and never
// expose an arbitrary URL or a method override to callers.
// https://docs.github.com/en/rest/pulls/pulls?apiVersion=2022-11-28
// https://docs.github.com/en/rest/actions/workflow-runs?apiVersion=2022-11-28
export function createGitHubAttentionClient({
  fetchImpl = globalThis.fetch, token, timeoutMs = 7_000, deadlineMs = 55_000,
} = {}) {
  if (typeof fetchImpl !== "function" || !Number.isInteger(timeoutMs) || timeoutMs < 1 || timeoutMs > 15_000 ||
      !Number.isInteger(deadlineMs) || deadlineMs < 1 || deadlineMs > 120_000) {
    throw new SourceError("invalid-options");
  }
  const auth = safeToken(token), deadline = performance.now() + deadlineMs;
  let count = 0, limited = false;

  async function get(path, query = {}) {
    if (limited) throw new SourceError("rate-limited");
    if (count >= MAX_REQUESTS) throw new SourceError("request-limit");
    const remaining = Math.ceil(deadline - performance.now());
    if (remaining <= 0) throw new SourceError("deadline");
    const url = new URL(API_ROOT + path, API_ORIGIN);
    if (url.origin !== API_ORIGIN || !url.pathname.startsWith(API_ROOT + "/")) {
      throw new SourceError("invalid-endpoint");
    }
    for (const [key, value] of Object.entries(query)) url.searchParams.set(key, String(value));
    const controller = new AbortController();
    const expired = new SourceError("timeout");
    let timer;
    count++;
    try {
      const timeout = new Promise((_, reject) => {
        timer = setTimeout(() => { reject(expired); controller.abort(); }, Math.min(timeoutMs, remaining));
      });
      const read = async () => {
        let response;
        try {
          response = await fetchImpl(url.href, {
            method: "GET", redirect: "error", cache: "no-store", credentials: "omit", signal: controller.signal,
            headers: {
              Accept: "application/vnd.github+json",
              "X-GitHub-Api-Version": "2022-11-28",
              "User-Agent": "ReflexCore-GitHub-Attention",
              ...(auth ? { Authorization: "Bearer " + auth } : {}),
            },
          });
        } catch {
          // Do not surface arbitrary fetch errors, URLs, response bodies or credentials.
          throw new SourceError("network");
        }
        if (!response?.headers?.get || !Number.isInteger(response.status)) throw new SourceError("invalid-response");
        if (response.redirected || (response.url && response.url !== url.href) ||
            (response.status >= 300 && response.status < 400)) {
          void response.body?.cancel().catch(() => {});
          throw new SourceError("redirect");
        }
        if (response.status !== 200) {
          const code = statusCode(response);
          if (code === "rate-limited") limited = true;
          void response.body?.cancel().catch(() => {});
          throw new SourceError(code);
        }
        return { value: await parseResponse(response), link: response.headers.get("link") };
      };
      return await Promise.race([read(), timeout]);
    } finally {
      clearTimeout(timer);
    }
  }

  return {
    async listOpen(limit) {
      if (!Number.isInteger(limit) || limit < 1 || limit > 12) throw new SourceError("invalid-limit");
      const { value, link } = await get("/pulls", {
        state: "open", per_page: limit + 1, sort: "updated", direction: "desc",
      });
      if (!Array.isArray(value) || value.length > limit + 1 || value.some(pr => !isNumber(pr?.number))) {
        throw new SourceError("invalid-pulls");
      }
      const numbers = [...new Set(value.map(pr => pr.number))];
      return {
        numbers: numbers.slice(0, limit),
        truncated: numbers.length > limit || /rel="next"/iu.test(link ?? ""),
        listChanged: numbers.length !== value.length,
      };
    },
    async readPull(number) {
      if (!isNumber(number)) throw new SourceError("invalid-pr");
      const { value: pr } = await get("/pulls/" + number);
      if (pr?.number !== number || !isNumber(pr.id) || !isNumber(pr.base?.repo?.id) ||
          !sameRepository(pr.base?.repo?.full_name) || typeof pr.head?.sha !== "string" || !SHA.test(pr.head.sha) ||
          typeof pr.base.sha !== "string" || !SHA.test(pr.base.sha) || !isRef(pr.base.ref) ||
          (pr.head.ref != null && !isRef(pr.head.ref)) ||
          !["open", "closed"].includes(pr.state) || typeof pr.draft !== "boolean") {
        throw new SourceError("invalid-pr");
      }
      const { base } = pr;
      return {
        number: pr.number, id: pr.id, state: pr.state, draft: pr.draft,
        head: { sha: pr.head.sha.toLowerCase(), ref: pr.head.ref, repo: repoIdentity(pr.head.repo) },
        base: { ref: base.ref, sha: base.sha.toLowerCase(), repo: repoIdentity(base.repo) },
        mergeable: pr.mergeable, mergeable_state: pr.mergeable_state,
      };
    },
    async readRuntime(sha) {
      if (typeof sha !== "string" || !SHA.test(sha)) throw new SourceError("invalid-head");
      const seen = new Set(), runs = [];
      let expected;
      for (let page = 1; page <= MAX_RUN_PAGES; page++) {
        const { value, link } = await get(WORKFLOW, {
          head_sha: sha.toLowerCase(), event: "pull_request", per_page: RUN_PAGE_SIZE, page,
        });
        if (!Number.isSafeInteger(value?.total_count) || value.total_count < 0 ||
            !Array.isArray(value.workflow_runs) || value.workflow_runs.length > RUN_PAGE_SIZE) {
          throw new SourceError("invalid-runs");
        }
        expected ??= value.total_count;
        if (expected !== value.total_count ||
            value.workflow_runs.length !== Math.max(0, Math.min(RUN_PAGE_SIZE, expected - runs.length))) {
          throw new SourceError("runtime-window-changed");
        }
        if (expected > RUN_PAGE_SIZE * MAX_RUN_PAGES) throw new SourceError("runtime-window-incomplete");
        for (const row of value.workflow_runs) {
          if (!isNumber(row?.id) || seen.has(row.id)) throw new SourceError("invalid-runs");
          seen.add(row.id);
          const { id, name, path, head_sha, event, status, conclusion, run_attempt, run_number,
            created_at, updated_at, run_started_at, pull_requests, repository, head_repository, head_branch } = row;
          runs.push({ id, name, path, head_sha, event, status, conclusion, run_attempt, run_number,
            created_at, updated_at, run_started_at, head_branch,
            repository: repoIdentity(repository), head_repository: repoIdentity(head_repository),
            pull_requests: Array.isArray(pull_requests) ? pull_requests.map(pr => ({
              id: pr?.id, number: pr?.number, url: pr?.url,
              head: { sha: pr?.head?.sha, ref: pr?.head?.ref, repo: repoIdentity(pr?.head?.repo) },
              base: { sha: pr?.base?.sha, ref: pr?.base?.ref, repo: repoIdentity(pr?.base?.repo) },
            })) : null });
        }
        if (runs.length === expected && !/rel="next"/iu.test(link ?? "")) return runs;
        if (runs.length === expected) throw new SourceError("runtime-window-changed");
      }
      throw new SourceError("runtime-window-incomplete");
    },
  };
}

function staleReason(before, after) {
  if (after.id !== before.id || after.base.repo.id !== before.base.repo.id) return "pr-identity-changed";
  if (after.state !== before.state) return "pr-state-changed";
  if (after.head.sha !== before.head.sha) return "head-changed";
  const beforeRepo = before.head.repo, afterRepo = after.head.repo;
  const canonical = value => typeof value === "string" ? value.toLowerCase() : value;
  if (before.head.ref !== after.head.ref || beforeRepo?.id !== afterRepo?.id ||
      canonical(beforeRepo?.full_name) !== canonical(afterRepo?.full_name) ||
      canonical(beforeRepo?.url) !== canonical(afterRepo?.url)) return "head-source-changed";
  if (after.base.ref !== before.base.ref || after.base.sha !== before.base.sha) return "base-changed";
  if (after.draft !== before.draft) return "draft-changed";
  return null;
}

export async function readAttention({
  prNumber = null, limit = 6, token = process.env.GH_TOKEN, fetchImpl, timeoutMs, deadlineMs,
} = {}) {
  if (prNumber !== null && !isNumber(prNumber)) throw new SourceError("invalid-pr");
  if (!Number.isInteger(limit) || limit < 1 || limit > 12) throw new SourceError("invalid-limit");
  const scope = { prNumber, limit, truncated: false };
  const rows = [], issues = [];
  const output = state => ({ repo: ATTENTION_REPO, rows, scope, source: { state, issues } });
  let client, numbers;
  try {
    client = createGitHubAttentionClient({ fetchImpl, token, timeoutMs, deadlineMs });
    if (prNumber === null) {
      const list = await client.listOpen(limit);
      numbers = list.numbers;
      scope.truncated = list.truncated;
      if (list.listChanged) issues.push({ code: "list-changed" });
    } else numbers = [prNumber];
  } catch (error) {
    issues.push({ code: sourceCode(error) });
    return output("unavailable");
  }

  for (const number of numbers) {
    let before;
    try {
      before = await client.readPull(number);
    } catch (error) {
      const code = sourceCode(error);
      issues.push({ code, number });
      if (["rate-limited", "deadline", "request-limit"].includes(code)) break;
      continue;
    }
    if (before.state === "closed") {
      if (prNumber === null) issues.push({ code: "list-state-changed", number });
      const row = summarizePull(before, null, { repo: ATTENTION_REPO });
      if (row) rows.push(row);
      continue;
    }
    let workflowRuns, runtimeIssue;
    try {
      workflowRuns = await client.readRuntime(before.head.sha);
    } catch (error) {
      workflowRuns = null;
      runtimeIssue = sourceCode(error);
    }

    let current, issue;
    try {
      current = await client.readPull(number);
      issue = staleReason(before, current);
    } catch (error) {
      issue = sourceCode(error);
      current = { ...before, mergeable: null, mergeable_state: "unknown" };
    }
    const sourceIssue = issue || runtimeIssue;
    if (sourceIssue) issues.push({ code: sourceIssue, number });
    const row = summarizePull(current, sourceIssue ? null : workflowRuns, { repo: ATTENTION_REPO });
    if (row) rows.push(sourceIssue ? { ...row, sourceIssue } : row);
    if (["rate-limited", "deadline", "request-limit"].includes(sourceIssue)) break;
  }
  // Hitting the requested top-N list limit is scope, not failed evidence.
  return output(issues.length ? (rows.length ? "partial" : "unavailable") : "ok");
}
