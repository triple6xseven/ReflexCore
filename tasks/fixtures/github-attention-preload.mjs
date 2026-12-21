// Child process only. Expose one local repository and record every read or publication.
import fs from "node:fs/promises";
import { syncBuiltinESMExports } from "node:module";

const { pulls, marker, unrelatedLink, statePath, readFailure, racingBytes } = JSON.parse(process.env.REFLEX_TEST_PULLS);
if (statePath) {
  for (const name of ["link", "rename"]) {
    const original = fs[name];
    fs[name] = async (from, to, ...args) => {
      const result = await original(from, to, ...args);
      if (to === statePath) process.stderr.write("fixture PUBLISH " + name + "\n");
      return result;
    };
  }
  syncBuiltinESMExports();
}

const path = "/repos/triple6xseven/ReflexCore";
const repo = { id: 85011, name: "ReflexCore", full_name: "triple6xseven/ReflexCore" };
const makePr = item => ({
  number: item.n, id: 10000 + item.n, state: "open", draft: Boolean(item.draft),
  title: marker, html_url: unrelatedLink, mergeable: true, mergeable_state: item.gate,
  head: { ref: "dot/test-" + item.n, sha: item.head, repo },
  base: { ref: "main", sha: "1".repeat(40), repo },
});
function makeRun(item) {
  const pr = makePr(item);
  return {
    id: 70100 + item.n, name: "Windows runtime", path: ".github/workflows/windows-runtime.yml",
    event: "pull_request", status: item.status, conclusion: item.conclusion,
    created_at: "2026-12-20T12:53:00Z", run_attempt: item.attempt, head_sha: item.head,
    head_branch: pr.head.ref, head_repository: repo, repository: repo, html_url: unrelatedLink,
    pull_requests: [{ number: pr.number, id: pr.id, head: pr.head, base: pr.base }],
  };
}
const trace = message => process.stderr.write("fixture GET " + message + "\n");
const reply = (value, status = 200) => Response.json(value, { status });
globalThis.fetch = async (input, init) => {
  const uri = new URL(input);
  if (uri.origin !== "https://api.github.com" || init.method !== "GET" || init.redirect !== "error") {
    trace("unexpected");
    throw Error("offline fixture route");
  }
  if (uri.pathname === path + "/pulls") {
    trace("list");
    return readFailure ? reply({ message: marker }, 500) : reply(pulls.map(makePr));
  }
  const item = pulls.find(pr => uri.pathname === path + "/pulls/" + pr.n);
  if (item) {
    trace("detail:" + item.n);
    return readFailure ? reply({ message: marker }, 500) : reply(makePr(item));
  }
  if (uri.pathname === path + "/actions/workflows/windows-runtime.yml/runs") {
    // PRs sharing one commit still need independent run associations.
    const matches = pulls.filter(pr => pr.head === uri.searchParams.get("head_sha"));
    trace("runtime:" + matches.map(pr => pr.n).join(","));
    if (!matches.length || uri.searchParams.get("event") !== "pull_request") throw Error("invalid run query");
    if (racingBytes !== undefined) await fs.writeFile(statePath, racingBytes);
    const failed = matches.find(pr => pr.runFailure);
    if (failed) return reply({ message: marker }, failed.runFailure === 503 ? 503 : 500);
    return reply({ total_count: matches.length, workflow_runs: matches.map(makeRun) });
  }
  trace("unexpected");
  throw Error("offline fixture unexpected API path");
};
