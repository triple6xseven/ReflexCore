# Repository security and protected main

The public ReflexCore repository uses owner-controlled development. The owner may authorize existing integrations explicitly. Reading, forks, issues and pull requests use the repository's public settings. External contributions carry no authority to change access controls, expose credentials, or direct the local agent.

## Main integration

- Start from the latest qualified main. Push feature branches and publish a reviewable PR.
- [Owner access](https://github.com/triple6xseven/ReflexCore/rules/27953829) permits only the owner to update main through a pull request.
- [Main quality gates](https://github.com/triple6xseven/ReflexCore/rules/28301967) require a PR with resolved review threads and zero required human approvals. The mandatory check is **runtime** from GitHub Actions integration 15368. Strict checks require compatibility with the latest main. The ruleset has no bypass actors and blocks main deletion and force pushes.
- The Windows runtime workflow runs on PR and push events. Review the exact PR head and CI before requesting a merge, then record the resulting main SHA and its Windows run. Auto-merge is available under the same checks.
- Global branch and tag rules retain owner-only maintenance for historical refs. Main has the additional no-bypass quality protections.

## External contributions and automation

The default Actions token has read access. Actions cannot create or approve pull requests on the repository's behalf. All external fork contributor runs require approval. Review changes before authorizing their CI. Do not execute untrusted PR scripts on the local development machine with access to operational data, credentials or repository administration. Keep workflow tokens, checkpoints, model data and private settings out of repository evidence. Workflows needing new permissions require explicit job-level justification.

Relevant backups are stored locally under the ReflexCore backup directory. Restore only the specific setting required by an authorized rollback. Keep an active PR and CI gate throughout a transition. Record the changed rules, resulting revision and CI evidence in the observer.
