#!/usr/bin/env python3
"""Observe equal literal text under six real repository provenance statuses.

Uses only an owned temporary Git fixture and the pinned portable #405 reader.
No native Windows observer, model, task state, remote service, or user checkout.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

READER_SHA256 = "81c35fadbefd16492385434f58523b04529b7cbc5bc6440e5212ea8a6fc7d123"
CATALOG = "docs/engineering-knowledge.json"
SHARD = "docs/knowledge/status-fixture.json"
REFERENCE = "docs/status-source.md"
STABLE = "src/status-stable.rs"
DIRTY = "src/status-dirty.rs"
SCOPE = "bridge"
TOPIC = "status-fixture"
STATEMENT = "Synthetic condition: the sample lamp is blue. \u0422\u0435\u0441\u0442 \U0001f4a1"
RATIONALE = "Fixture rationale: identical text does not establish identical provenance."
FIELDS = {"statement": STATEMENT, "rationale": RATIONALE}
STATUS_IDS = {
    "active": "status-active",
    "stale": "status-dirty",
    "superseded": "status-superseded",
    "historical": "status-historical",
    "invalidated": "status-invalidated",
    "uncertain": "status-active",
}


def require(condition, reason):
    if not condition:
        raise AssertionError(reason)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def compact_bytes(value):
    return (json.dumps(value, ensure_ascii=False, separators=(",", ":"), allow_nan=False) + "\n").encode("utf-8")


def fixture_env(root):
    # Do not inherit host repository/config overrides, credentials or identity.
    env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    env.update({
        "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull,
        "GIT_ATTR_NOSYSTEM": "1", "GIT_TERMINAL_PROMPT": "0", "GIT_OPTIONAL_LOCKS": "0",
        "GIT_AUTHOR_NAME": "Owned Status Fixture", "GIT_AUTHOR_EMAIL": "fixture@example.invalid",
        "GIT_COMMITTER_NAME": "Owned Status Fixture", "GIT_COMMITTER_EMAIL": "fixture@example.invalid",
        "GIT_AUTHOR_DATE": "2001-02-03T04:05:06+00:00", "GIT_COMMITTER_DATE": "2001-02-03T04:05:06+00:00",
        "LC_ALL": "C.UTF-8", "TZ": "UTC", "XDG_CONFIG_HOME": str(root / "empty-xdg"),
    })
    return env


def run(cwd, env, argv, *, input=None, check=True):
    result = subprocess.run(argv, cwd=cwd, env=env, input=input, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, timeout=30, check=False)
    if check and result.returncode:
        raise RuntimeError(f"owned fixture command failed ({result.returncode}): {result.stderr.decode('utf-8', 'replace')}")
    return result


def git(repo, env, *args, input=None, check=True):
    return run(repo, env, ["git", *args], input=input, check=check)


def git_text(repo, env, *args):
    return git(repo, env, *args).stdout.decode("utf-8").strip()


def write(repo, relative, data):
    path = repo / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def commit(repo, env, message, timestamp):
    d = dict(env, GIT_AUTHOR_DATE=timestamp, GIT_COMMITTER_DATE=timestamp)
    git(repo, d, "add", "--all")
    git(repo, d, "commit", "--quiet", "-m", message)
    return git_text(repo, d, "rev-parse", "HEAD")


def record(record_id, baseline, *, kind="decision", dependency=STABLE, supersedes=None):
    value = {
        "id": record_id, "component": SCOPE, "topic": TOPIC, "kind": kind,
        "statement": STATEMENT, "rationale": RATIONALE, "reference": REFERENCE,
        "commit": baseline, "tested_commit": baseline, "dependencies": [dependency],
        "created": "2001-02-03", "validated": "2001-02-03",
    }
    if supersedes is not None:
        value["supersedes"] = supersedes
    return value


def descriptor(reader, repo, env, scope, record_id, field, expected=None):
    cmd = [str(reader), "evidence", scope, record_id, field]
    if expected is not None:
        cmd.append(expected)
    raw = run(repo, env, cmd)
    return json.loads(raw.stdout.decode("utf-8"))


def assert_descriptor(value, *, status, record_id, field, head, baseline, catalogue, blob):
    text = FIELDS[field]
    expected = {
        "scope": SCOPE, "record_id": record_id, "topic": TOPIC, "field": field,
        "offset": 0, "length": len(text.encode("utf-8")), "text": text,
        "sha256": sha(text.encode("utf-8")), "source_revision": head,
        "record_commit": baseline, "tested_commit": baseline, "source": REFERENCE,
        "status": status, "catalogue_blob": catalogue, "record_blob": blob,
    }
    require(value == expected, f"unexpected actual descriptor for {record_id}/{field}/{status}")


def observe_pair(reader, repo, env, status, record_id, head, baseline, catalogue, blob):
    output = {}
    for field, literal in FIELDS.items():
        digest = sha(literal.encode("utf-8"))
        value = descriptor(reader, repo, env, SCOPE, record_id, field, digest)
        assert_descriptor(value, status=status, record_id=record_id, field=field,
                          head=head, baseline=baseline, catalogue=catalogue, blob=blob)
        output[field] = value
    return output


def cache_state(private):
    return {path.name: (sha(path.read_bytes()), path.stat().st_size, path.stat().st_mtime_ns)
            for path in sorted(private.glob("reflex*.sqlite*"))}


def status_transition(first, second, old_status, new_status):
    for field in FIELDS:
        require(first[field]["status"] == old_status, "unexpected transition input")
        require(second[field]["status"] == new_status, "unexpected transition output")
        require({**first[field], "status": new_status} == second[field],
                f"non-status descriptor field changed: {field}")


def witness(reader, expected_reader_sha):
    require(reader.is_file() and not reader.is_symlink(), "expected regular portable reader")
    require(sha(reader.read_bytes()) == expected_reader_sha, "portable reader hash mismatch")
    with tempfile.TemporaryDirectory(prefix="zxc-typed-status-owned-") as temporary:
        root = Path(temporary)
        repo = root / "full"
        repo.mkdir()
        (root / "empty-template").mkdir()
        env = fixture_env(root)
        git(repo, env, "init", "--quiet", "--initial-branch=main", "--object-format=sha1",
            "--template=" + str(root / "empty-template"))
        git(repo, env, "config", "--local", "core.autocrlf", "false")
        git(repo, env, "config", "--local", "core.filemode", "false")
        write(repo, REFERENCE, b"Owned synthetic source. No external records.\n")
        write(repo, STABLE, b"// stable dependency\n")
        write(repo, DIRTY, b"// first dependency state\n")
        baseline = commit(repo, env, "owned fixture source", "2001-02-03T04:05:06+00:00")
        records = [
            record("status-active", baseline),
            record("status-dirty", baseline, dependency=DIRTY),
            record("status-superseded", baseline),
            record("status-replacement", baseline, supersedes="status-superseded"),
            record("status-historical", baseline, kind="experiment"),
            record("status-invalidated", baseline, kind="invalidation"),
        ]
        directory = {"schema": 2, "routes": [{"component": SCOPE, "topic": TOPIC,
                       "shard": "status-fixture", "keys": ["literal condition"],
                       "record_ids": [item["id"] for item in records]}]}
        shard = {"schema": 1, "records": records}
        write(repo, CATALOG, compact_bytes(directory))
        shard_bytes = compact_bytes(shard)
        write(repo, SHARD, shard_bytes)
        head = commit(repo, env, "owned fixture catalogue", "2001-02-03T04:05:07+00:00")
        catalogue = git_text(repo, env, "rev-parse", f"{head}:{CATALOG}")
        blob = git_text(repo, env, "rev-parse", f"{head}:{SHARD}")
        private = repo / ".git"
        require(git_text(repo, env, "rev-parse", "--is-shallow-repository") == "false", "expected full history")
        require(not cache_state(private), "unexpected existing SQLite fixture state")
        require(git(repo, env, "merge-base", "--is-ancestor", baseline, head).returncode == 0, "missing full-history ancestor")
        observed = {"active": observe_pair(reader, repo, env, "active", STATUS_IDS["active"], head, baseline, catalogue, blob)}
        # Optional expected digest is only a binding check, not a way to select
        # alternate text. An unbound lookup of both fields must be identical.
        for field in FIELDS:
            require(descriptor(reader, repo, env, SCOPE, STATUS_IDS["active"], field) == observed["active"][field],
                    "bound and unbound exact descriptor differ")
        require(not cache_state(private), "direct lookup created a private cache")
        dirty_before = observe_pair(reader, repo, env, "active", STATUS_IDS["stale"], head, baseline, catalogue, blob)
        # Existing deliberately malformed cache is a negative witness, never
        # opened as SQLite by the exact reader.
        cache = private / "reflex-knowledge-index-v1.sqlite"
        cache.write_bytes(b"not a SQLite database; owned negative fixture\n")
        poisoned = cache_state(private)
        index_before = sha((private / "index").read_bytes())
        write(repo, DIRTY, b"// dirty dependency with distinct changed bytes\n")
        require(git(repo, env, "diff", "--quiet", "--", DIRTY, check=False).returncode == 1,
                "dirty dependency change not observed")
        require(git(repo, env, "diff", "--cached", "--quiet").returncode == 0, "fixture dirty change was staged")
        for status in ("stale", "superseded", "historical", "invalidated"):
            observed[status] = observe_pair(reader, repo, env, status, STATUS_IDS[status], head, baseline, catalogue, blob)
        status_transition(dirty_before, observed["stale"], "active", "stale")
        require(observe_pair(reader, repo, env, "active", STATUS_IDS["active"], head, baseline, catalogue, blob) == observed["active"],
                "unrelated dirty dependency changed active record")
        require(cache_state(private) == poisoned, "direct lookup changed poisoned cache")
        # Shallow file:// clone from only the local owned repo. Commit 1 is
        # absent, while HEAD and both committed blob identities stay equal.
        shallow = root / "shallow"
        git(root, env, "-c", "protocol.file.allow=always", "clone", "--quiet", "--no-local",
            "--depth", "1", "--no-tags", "--single-branch", "--branch", "main",
            "-c", "core.autocrlf=false", repo.as_uri(), str(shallow))
        require(git_text(shallow, env, "rev-parse", "--is-shallow-repository") == "true", "expected genuine shallow clone")
        require(git_text(shallow, env, "rev-parse", "HEAD") == head, "shallow HEAD changed")
        require(git(shallow, env, "cat-file", "-e", f"{baseline}^{{commit}}", check=False).returncode != 0,
                "shallow clone unexpectedly has source commit")
        observed["uncertain"] = observe_pair(reader, shallow, env, "uncertain", STATUS_IDS["uncertain"], head, baseline, catalogue, blob)
        status_transition(observed["active"], observed["uncertain"], "active", "uncertain")
        require(not cache_state(shallow / ".git"), "shallow direct lookup created cache")
        # A foreign scope must not inherit the literal record, even when the
        # exact ID and digest are supplied.
        require(descriptor(reader, repo, env, "mcp", STATUS_IDS["active"], "statement", sha(STATEMENT.encode("utf-8"))) is None,
                "foreign scope returned an evidence descriptor")
        # Valid-looking but incorrect digest: no descriptor or text on stdout,
        # no leaked literal on stderr, no cache/index modification.
        wrong = {}
        for field in FIELDS:
            response = run(repo, env, [str(reader), "evidence", SCOPE, STATUS_IDS["active"], field, "0" * 64], check=False)
            require(response.returncode != 0 and not response.stdout, "wrong digest returned output")
            require(b"Knowledge evidence digest mismatch" in response.stderr, "unexpected digest error")
            require(FIELDS[field].encode("utf-8") not in response.stderr, "digest error leaked literal text")
            wrong[field] = {"nonzero_exit": True, "empty_stdout": True, "literal_absent_from_stderr": True}
        # Actual Git replacement of the committed shard blob. Confirm normal
        # Git resolves the replacement; exact evidence must ignore it.
        replacement_records = [dict(item, statement="Replacement fixture text, not committed literal.")
                               if item["id"] == STATUS_IDS["active"] else item for item in records]
        replacement_bytes = compact_bytes({"schema": 1, "records": replacement_records})
        replacement_blob = git(repo, env, "hash-object", "-w", "--stdin", input=replacement_bytes).stdout.decode("ascii").strip()
        require(replacement_blob != blob, "replacement blob unexpectedly identical")
        git(repo, env, "replace", blob, replacement_blob)
        require(git(repo, env, "cat-file", "blob", blob).stdout == replacement_bytes,
                "normal Git did not resolve actual replacement")
        require(git(repo, env, "--no-replace-objects", "cat-file", "blob", blob).stdout == shard_bytes,
                "non-replacing Git did not preserve original blob")
        require(observe_pair(reader, repo, env, "active", STATUS_IDS["active"], head, baseline, catalogue, blob) == observed["active"],
                "replacement changed evidence descriptor")
        require(cache_state(private) == poisoned, "wrong hash or replace-ref lookup changed cache")
        require(sha((private / "index").read_bytes()) == index_before, "read-only evidence changed Git index bytes")
        # Every descriptor comes from the actual reader. Summaries only label
        # what the synthetic fixture changed; they never manufacture statuses.
        result = {
            "schema": "reflexcore.typed-status-witness.v1",
            "reader_sha256": expected_reader_sha, "source_revision": head, "record_commit": baseline,
            "descriptors": {status: observed[status]["statement"] for status in STATUS_IDS},
            "rationale_descriptors": {status: observed[status]["rationale"] for status in STATUS_IDS},
            "status_notes": {
                "active": "Full history, committed evidence and dependency match.",
                "stale": "Separate dependency dirty in checkout, not staged; before/after descriptor differs only in status.",
                "superseded": "Explicit same-topic successor supersedes the older record.",
                "historical": "Record kind experiment, committed history present.",
                "invalidated": "Record kind invalidation, committed history present.",
                "uncertain": "Depth-one local clone retains same HEAD and blobs but source commit absent; full/shallow descriptor differs only in status.",
            },
            "checks": {"absent_cache_stays_absent": True, "poisoned_cache_unchanged": True,
                       "git_index_bytes_unchanged": True, "foreign_scope_null": True,
                       "wrong_sha": wrong, "git_replace_ref_ignored": True,
                       "active_vs_stale_same_record_only_status": True,
                       "active_vs_uncertain_same_record_only_status": True,
                       "all_statement_utf8_equal": True, "all_rationale_utf8_equal": True},
        }
        return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reader", type=Path, required=True)
    parser.add_argument("--reader-sha256", default=READER_SHA256,
                        help="exact SHA-256 of the approved portable reader; default #405 witness")
    args = parser.parse_args()
    result = witness(args.reader, args.reader_sha256)
    print(json.dumps(result, ensure_ascii=True, separators=(",", ":"), allow_nan=False))


if __name__ == "__main__":
    main()
