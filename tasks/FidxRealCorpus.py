"""Stage pinned public source files into an owned File Intelligence fixture."""

import hashlib
from io import BytesIO
from pathlib import Path
import os
import re
import runpy
import subprocess
import tarfile
import tomllib
from types import SimpleNamespace


fixture = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FileIntelligence.py"))))
MAX_PATHS = 20_000
MAX_BYTES = 512 << 20
MAX_MEMBER_BYTES = 16 << 20
MAX_CRATES = 150
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
DEFAULT_CACHE = Path("registry/cache/index.crates.io-1949cf8c6b5b557f")
WINDOWS_INVALID = re.compile(
    r'[<>:"\\|?*\x00-\x1f]|[ .]$|^(?:con|prn|aux|nul|com[1-9\u00b9\u00b2\u00b3]|'
    r'lpt[1-9\u00b9\u00b2\u00b3])(?:\.|$)',
    re.IGNORECASE,
)


def git(repo, *args):
    return ["git", "--no-replace-objects", "-C", str(repo), *args]


def git_output(repo, *args):
    return subprocess.check_output(git(repo, *args), timeout=30)


def parts_for(name):
    parts = tuple(name.split("/"))
    fixture.require(all(part and part not in {".", ".."} and not WINDOWS_INVALID.search(part)
                        for part in parts), "Archive contains an unsafe Windows path")
    return parts


def git_manifest(repo, revision):
    manifest = {}
    records = git_output(repo, "ls-tree", "-r", "-l", "-z", revision).split(b"\0")
    for record in filter(None, records):
        fields, raw_path = record.split(b"\t", 1)
        mode, kind, oid, size = fields.decode("ascii").split()
        fixture.require(mode in {"100644", "100755"} and kind == "blob",
                        "The benchmark tree must contain ordinary tracked files")
        parts = parts_for(raw_path.decode("utf-8"))
        fixture.require(parts not in manifest, "Duplicate file in Git tree")
        manifest[parts] = (oid, int(size))
    fixture.require(0 < len(manifest) <= MAX_PATHS, "Git tree exceeds the benchmark path budget")
    return manifest


class Corpus:
    def __init__(self, workspace):
        self.workspace = workspace
        self.names = {}
        self.files = 0
        self.directories = 1
        self.logical_bytes = 0

    def summary(self):
        return dict(files=self.files, directories=self.directories, logical_bytes=self.logical_bytes)

    def register_name(self, parts):
        name = "/".join(parts)
        known = self.names.setdefault(name.casefold(), name)
        fixture.require(known == name, "Archive contains Windows case-colliding paths")
        fixture.require(len(self.names) <= MAX_PATHS, "Benchmark corpus exceeds the path budget")

    def directory(self, parts):
        current = self.workspace.source
        for depth, part in enumerate(parts, 1):
            self.register_name(parts[:depth])
            current /= part
            if current not in self.workspace.directories:
                self.workspace.mkdir(current)
                self.directories += 1
        return current

    def file(self, parts, entry, archive, expected=None):
        self.register_name(parts)
        fixture.require(0 <= entry.size <= MAX_MEMBER_BYTES and not entry.issparse()
                        and self.logical_bytes + entry.size <= MAX_BYTES,
                        "Benchmark corpus exceeds the regular-file byte budget")
        with archive.extractfile(entry) as stream:
            content = stream.read(entry.size + 1)
        fixture.require(len(content) == entry.size, "Truncated benchmark file")
        if expected is not None:
            prefix = f"blob {len(content)}\0".encode("ascii")
            digest = hashlib.sha1(prefix + content, usedforsecurity=False).hexdigest()
            fixture.require((digest, len(content)) == expected, "Git archive bytes disagree with the tree")
        path = self.directory(parts[:-1]) / parts[-1]
        self.workspace.write(path, content)
        self.files += 1
        self.logical_bytes += entry.size


def stage_project(corpus, repo, revision):
    manifest = git_manifest(repo, revision)
    # The corpus uses committed bytes even when checkout converts line endings.
    arguments = git(repo, "-c", "core.autocrlf=false", "archive", "--format=tar", revision)
    with subprocess.Popen(arguments, stdout=subprocess.PIPE) as archive_process:
        try:
            with tarfile.open(fileobj=archive_process.stdout, mode="r|") as archive:
                for entry in archive:
                    parts = parts_for(entry.name)
                    if entry.isdir():
                        corpus.directory(parts)
                    else:
                        fixture.require(entry.isfile() and parts in manifest,
                                        "Git archive supplied an unknown file type or path")
                        corpus.file(parts, entry, archive, manifest.pop(parts))
            padding = archive_process.stdout.read((64 << 10) + 1)
            fixture.require(len(padding) <= 64 << 10 and not any(padding),
                            "Unexpected content after the Git archive")
            fixture.require(archive_process.wait(timeout=20) == 0 and not manifest,
                            "Git archive did not cover the pinned tree")
        finally:
            if archive_process.poll() is None:
                archive_process.kill()
                archive_process.wait(timeout=10)


def stage_crates(corpus, repo, revision, crate_cache):
    cache = crate_cache
    if cache is None:
        cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
        cache = cargo_home / DEFAULT_CACHE
    cache = Path(cache)
    fixture.require(cache.is_absolute(), "Use an absolute Cargo archive cache path")
    fixture.check_parents(cache)

    lock = git_output(repo, "show", f"{revision}:Cargo.lock")
    packages = [item for item in tomllib.loads(lock.decode("utf-8"))["package"] if "source" in item]
    fixture.require(0 < len(packages) <= MAX_CRATES, "Unexpected number of locked registry packages")
    prefix = ("cargo-registry",)
    registry = corpus.workspace.source / prefix[0]
    fixture.require(not registry.exists(), "Registry corpus collides with the project tree")
    before = corpus.summary()
    records = []
    for package in packages:
        name, version = package["name"], package["version"]
        package_name = f"{name}-{version}"
        expected = package.get("checksum", "")
        fixture.require(package["source"] == REGISTRY and re.fullmatch(r"[a-z0-9_+-]+", name)
                        and re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:[-+][A-Za-z0-9.+-]+)?", version)
                        and re.fullmatch(r"[0-9a-f]{64}", expected), "Unapproved Cargo archive identity")
        path = cache / f"{package_name}.crate"
        fixture.identity(path, False)
        with open(fixture.long_path(path), "rb") as stream:
            content = stream.read(MAX_MEMBER_BYTES + 1)
        fixture.require(len(content) <= MAX_MEMBER_BYTES and hashlib.sha256(content).hexdigest() == expected,
                        f"Cached crate failed its locked checksum: {package_name}")
        start = corpus.summary()
        with tarfile.open(fileobj=BytesIO(content), mode="r:gz") as archive:
            for entry in archive:
                parts = parts_for(entry.name)
                fixture.require(parts[0] == package_name, "Registry archive has an unexpected prefix")
                if entry.isdir():
                    corpus.directory(prefix + parts)
                else:
                    fixture.require(entry.isfile(), "Registry archive contains a non-file member")
                    corpus.file(prefix + parts, entry, archive)
        count = corpus.files - start["files"]
        fixture.require(count > 0, "Registry archive did not provide any files")
        records.append(dict(name=name, version=version, sha256=expected, files=count,
                            logical_bytes=corpus.logical_bytes - start["logical_bytes"]))
    totals = {key: value - before[key] for key, value in corpus.summary().items()}
    return dict(lock_sha256=hashlib.sha256(lock).hexdigest(), package_count=len(records),
                packages=records, **totals)


def stage(workspace, repo, revision, crate_cache, profile):
    """Populate only the existing owned source, preserving archive payload bytes."""
    fixture.require(os.name == "nt" and re.fullmatch(r"[0-9a-f]{40}", revision)
                    and profile in {"project", "project-deps"}, "Unsupported real-file corpus request")
    workspace.verify_root()
    fixture.require(workspace.source.parent == workspace.root
                    and fixture.identity(workspace.source, True) == workspace.directories[workspace.source]
                    and not any(workspace.source.iterdir()), "Expected an empty registered source folder")
    repo = Path(repo).resolve(strict=True)
    tree = git_output(repo, "rev-parse", "--verify", f"{revision}^{{tree}}").decode("ascii").strip()
    fixture.require(re.fullmatch(r"[0-9a-f]{40}", tree), "Expected an exact Git tree object")
    corpus = Corpus(workspace)
    stage_project(corpus, repo, revision)
    report = dict(profile=profile, revision=revision, git_tree=tree, project=corpus.summary())
    if profile == "project-deps":
        report["cargo_registry"] = stage_crates(corpus, repo, revision, crate_cache)
    return {**report, **corpus.summary()}
