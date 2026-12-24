"""Verify committed Reflex Delta checkpoints and read-only reports on generated NTFS files."""

import argparse
from contextlib import closing
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import secrets
import sqlite3
import stat
from types import SimpleNamespace


LIVE = Path(__file__).with_name("Test-FileIntelligence-Live.py")
BATCH = Path(__file__).with_name("Test-ReflexBatch.py")
INVENTORY = Path(__file__).with_name("Test-ShelfInventory.py")
live = SimpleNamespace(**runpy.run_path(str(LIVE)))
fixture = live.fixture
require = fixture.require
SAMPLES = 21


def require_ntfs(path):
    name = ctypes.create_unicode_buffer(32)
    query = ctypes.WinDLL("kernel32", use_last_error=True).GetVolumeInformationW
    query.argtypes = [wintypes.LPCWSTR, wintypes.LPWSTR, wintypes.DWORD, wintypes.LPDWORD,
                      wintypes.LPDWORD, wintypes.LPDWORD, wintypes.LPWSTR, wintypes.DWORD]
    query.restype = wintypes.BOOL
    require(query(path.anchor, None, 0, None, None, None, name, len(name)) and name.value == "NTFS",
            "The Delta witness requires an owned NTFS fixture")


def sources(workspace):
    return {path: (fixture.identity(path, True), fixture.source_witness(path))
            for path in (workspace.source, workspace.outside)}


def logical(root):
    # Count one visible size per physical identity, independently of the index.
    sizes = {}
    for _, st in fixture.nodes(root):
        if stat.S_ISREG(st.st_mode) and not st.st_file_attributes & fixture.REPARSE:
            sizes[st.st_dev, st.st_ino] = st.st_size
    return sum(sizes.values())


def scan(workspace, exe, coverage="complete"):
    scope = fixture.invoke(workspace, exe, "scan", {"root": str(workspace.source)})["result"]
    require(Path(scope["root"]) == workspace.source and scope["coverage"] == coverage,
            "The committed scan differs from the requested fixture or coverage")
    return scope


def delta(workspace, exe, scope, action, baseline=None, *, name=None, reject=False, samples=None, batch=None):
    request = dict(scope=scope["id"], generation=scope["generation"], action=action,
                   baseline=baseline["id"] if baseline else None)
    if name is not None:
        request["name"] = name
    if batch is not None:
        request["batch"] = batch
    worker = fixture.Worker(workspace, exe, "delta", request)
    run = worker.finish()
    result = run["result"]
    if reject:
        require(run["exit"] != 0 and result is None and run["stderr"],
                "Delta did not refuse an invalid " + action)
        return
    require(run["exit"] == 0 and result is not None, f"Delta {action} failed: {run['stderr']}")
    require(result["scope"] == scope["id"] and
            all(result[k] == scope[k] for k in ("generation", "root", "scanned_utc_ms", "coverage")),
            "Delta lost the committed observation identity")
    if samples is not None:
        sample = {key: run[key] for key in ("elapsed_ms", "cpu_ms", "peak_working_set_bytes")}
        sample["stdout_bytes"] = len(worker.output)
        # Windows transfer counters include pipes and cached reads, not just physical disk I/O.
        counters = (ctypes.c_ulonglong * 6)()
        io = ctypes.WinDLL("kernel32", use_last_error=True).GetProcessIoCounters
        io.argtypes = [wintypes.HANDLE, ctypes.c_void_p]
        io.restype = wintypes.BOOL
        if io(int(worker.child._handle), ctypes.byref(counters)):
            sample.update(read_transfer_bytes=counters[3], write_transfer_bytes=counters[4])
        samples.append(sample)
    saved = result["baseline"]
    if action in ("compare", "compare_batch"):
        require(saved == baseline and isinstance(result["report"], dict), "Comparison lost its checkpoint")
        return result["report"]
    require(result["report"] is None, "A non-comparison unexpectedly included a report")
    if action == "save":
        require(saved["name"] == name and re.fullmatch("[0-9a-f]{56}", saved["id"])
                and (not baseline or saved["id"] != baseline["id"])
                and all(saved[k] == scope[k] for k in ("generation", "scanned_utc_ms", "coverage")),
                "Incorrect checkpoint name, handle or generation")
    if action == "forget":
        require(saved is None, "The forgotten checkpoint is still attached")
    return saved


def changes(workspace, exe):
    checks = workspace.report["checks"]
    root, outside = workspace.source, workspace.outside
    build, covered = root / "build", root / "covered"
    workspace.mkdir(build)
    workspace.mkdir(covered)
    for path, size in ((build / "resize.log", 3), (build / "gone.log", 4), (root / "old.txt", 7),
                       (root / "same.bin", 5), (root / "linked.bin", 19), (root / "date.txt", 11),
                       (root / "stable.txt", 123), (covered / "retained.bin", 8)):
        workspace.write(path, b"x" * size)
    before = sources(workspace)
    old_bytes = logical(root)
    first = scan(workspace, exe)
    require(delta(workspace, exe, first, "status") is None, "Unexpected initial checkpoint")
    original = delta(workspace, exe, first, "save", name="Before – Ω")
    delta(workspace, exe, first, "compare", original, reject=True)
    require(sources(workspace) == before, "Initial scan or save changed generated files")

    # Mutations belong to the fixture alone. Keep the replaced file alive to rule out ID reuse.
    workspace.move(root / "old.txt", root / "Renamed-Ω.txt")
    workspace.move(root / "same.bin", outside / "original.bin")
    workspace.write(root / "same.bin", b"x" * 5)
    workspace.overwrite(build / "resize.log", b"y" * 11)
    workspace.write(build / "Résumé.txt", b"z" * 9)
    workspace.hardlink(root / "linked.bin", build / "alias.bin")
    workspace.delete(build / "gone.log")
    for path, prior, offset in ((root / "date.txt", root / "date.txt", 60_000_000_000),
                                (root / "same.bin", outside / "original.bin", 0)):
        workspace.owned(path)
        require(fixture.identity(path, False) == workspace.files[path], "Unowned timestamp fixture")
        stamp = fixture.entry_stat(prior)
        os.utime(fixture.long_path(path), ns=(stamp.st_atime_ns, stamp.st_mtime_ns + offset))
        require(fixture.entry_stat(path).st_mtime_ns == stamp.st_mtime_ns + offset,
                "The timestamp mutation did not take effect")
    require(workspace.files[root / "same.bin"] != workspace.files[outside / "original.bin"]
            and fixture.sha256(root / "same.bin") == fixture.sha256(outside / "original.bin")
            and fixture.entry_stat(root / "linked.bin").st_nlink == 2,
            "Replacement or alias preconditions did not hold")
    after = sources(workspace)
    # A save after external edits still snapshots only the *committed* earlier observation.
    baseline = delta(workspace, exe, first, "save", original, name="Pinned before build")
    with closing(sqlite3.connect(workspace.db.as_uri() + "?mode=ro", uri=True)) as reader:
        body, digest = reader.execute(
            "SELECT document,digest FROM file_delta_checkpoint WHERE scope=?", (first["id"],)
        ).fetchone()
        document = json.loads(body)
        entries = document["observation"]["files"]
        require(hashlib.sha256(body).digest() == digest and document["id"] == baseline["id"]
                and len(entries) == 8 and entries[r"build\resize.log"]["size"] == 3
                and "old.txt" in entries and "Renamed-Ω.txt" not in entries
                and all(set(row) == {"id", "size", "created", "modified", "attributes"}
                        for row in entries.values()), "Stored metadata does not match the committed generation")
    current = scan(workspace, exe)
    require(current["id"] == first["id"] and current["generation"] == first["generation"] + 1,
            "Refresh did not advance this scope")
    for action in ("save", "compare", "forget"):
        name = "Unwanted replacement" if action == "save" else None
        delta(workspace, exe, first, action, baseline, name=name, reject=True)
        delta(workspace, exe, current, action, original, name=name, reject=True)
    delta(workspace, exe, current, "save", name="Unconditional replacement", reject=True)
    delta(workspace, exe, current, "save", baseline, name="x" * 61, reject=True)
    # Force write contention in the disposable DB. Interrupt one request before it
    # can publish, then let a second hit its own busy timeout. Neither may replace
    # the checkpoint. This is not a power-loss or mid-commit durability test.
    with closing(sqlite3.connect(workspace.db, isolation_level=None)) as lock:
        lock.execute("BEGIN IMMEDIATE")
        interrupted = fixture.Worker(workspace, exe, "delta", dict(
            scope=current["id"], generation=current["generation"], action="save",
            baseline=baseline["id"], name="Interrupted replacement"))
        unrelated = outside / "other-task.log"
        workspace.write(unrelated, b"unrelated activity")
        require(interrupted.child.poll() is None, "The writer exited before interruption")
        interrupted.child.kill()
        stopped = interrupted.finish()
        require(stopped["exit"] != 0 and stopped["result"] is None, "Interrupted save reported success")
        require(unrelated.read_bytes() == b"unrelated activity", "Unrelated write was altered")
        workspace.delete(unrelated)
        delta(workspace, exe, current, "save", baseline, name="Blocked replacement", reject=True)
        lock.rollback()
    require(delta(workspace, exe, current, "status") == baseline,
            "A failed replacement or process restart lost the valid checkpoint")
    report = delta(workspace, exe, current, "compare", baseline)
    expected = {
        "build/resize.log": ("metadata", 3, 11), "build/gone.log": ("missing", 4, None),
        "build/Résumé.txt": ("added", None, 9), "same.bin": ("replaced", 5, 5),
        "date.txt": ("metadata", 11, 11), "old.txt": ("uncertain", 7, None),
        "Renamed-Ω.txt": ("uncertain", None, 7), "build/alias.bin": ("uncertain", None, 19),
    }
    rows = {Path(row["path"]).as_posix(): (row["kind"], row["before"], row["after"])
            for row in report["rows"]}
    totals = dict(total=8, added=1, missing=1, replaced=1, metadata=2, uncertain=3, unchanged=3)
    require(rows == expected and len(report["rows"]) == len(expected)
            and all(report[key] == value for key, value in totals.items()),
            f"Delta disagreed with the independent change oracle: {rows}")
    require(report["net_bytes"] == logical(root) - old_bytes == 13
            and report["growth"] == [{"directory": "build", "bytes": 13}],
            "Alias bytes were double counted or directory growth was incorrect")
    require(sources(workspace) == after, "Checkpoint operations changed a generated source")
    checks["committed_generations"] = dict(**totals, net_logical_bytes=13, stale_refused=True,
                                           interrupted_before_commit=True, failed_replacement_preserved=True)
    workspace.persist()

    # A real skipped junction leaves the file alive behind exactly the same path.
    retired = outside / "covered"
    live.move_directory(workspace, covered, retired)
    require(workspace.junction(retired, covered), "Windows declined the generated NTFS junction")
    partial_sources = sources(workspace)
    partial = scan(workspace, exe, "partial")
    incomplete = delta(workspace, exe, partial, "compare", baseline)
    require(incomplete["net_bytes"] is None and not incomplete["growth"] and incomplete["missing"] == 0
            and any(Path(row["path"]).as_posix() == "covered/retained.bin" and row["kind"] == "uncertain"
                    for row in incomplete["rows"])
            and fixture.identity(retired / "retained.bin", False) == workspace.files[retired / "retained.bin"],
            "A skipped subtree produced a confident absence or growth claim")
    require(sources(workspace) == partial_sources, "Partial comparison changed the source")
    saved_root = workspace.root / "previous"
    live.move_directory(workspace, root, saved_root)
    workspace.mkdir(root)
    workspace.write(root / "same.bin", b"new")
    preserved = sources(workspace)
    old_root = fixture.source_witness(saved_root)
    replacement = scan(workspace, exe)
    require(replacement["id"] == first["id"] and
            fixture.identity(saved_root, True) != fixture.identity(root, True), "Root replacement failed")
    delta(workspace, exe, replacement, "compare", baseline, reject=True)
    delta(workspace, exe, replacement, "save", baseline, name="Wrong root", reject=True)
    require(delta(workspace, exe, replacement, "status") == baseline, "Root replacement erased history")
    delta(workspace, exe, replacement, "forget", baseline)
    require(delta(workspace, exe, replacement, "status") is None, "Forget did not persist")
    delta(workspace, exe, replacement, "save", name="New root only")
    removed = fixture.invoke(workspace, exe, "remove", {"scope": replacement["id"]})["result"]
    require(removed == {"removed": True} and sources(workspace) == preserved
            and fixture.source_witness(saved_root) == old_root, "Scope removal changed either tree")
    with closing(sqlite3.connect(workspace.db.as_uri() + "?mode=ro", uri=True)) as reader:
        require(reader.execute("SELECT COUNT(*) FROM file_delta_checkpoint").fetchone() == (0,),
                "Removed scope retained orphan checkpoint metadata")
    checks["partial_and_replaced_root"] = dict(skipped=partial["skipped"], missing=0,
                                                root_refused=True, forget_verified=True, cascade_verified=True)
    workspace.persist()


def summarize(samples):
    require(len(samples) == SAMPLES, "Incomplete benchmark")
    common = set.intersection(*(set(sample) for sample in samples))
    return {key: fixture.percentile([sample[key] for sample in samples])
            for key in sorted(common) if all(sample[key] is not None for sample in samples)}


def bounded(workspace, exe):
    # 300 stable and 300 new files in 25 directories. Never generate a disk-scale corpus.
    root = workspace.source
    directories = [root / f"group-{count:02d}" for count in range(1, 26)]
    for directory in directories:
        workspace.mkdir(directory)
        for i in range(12):
            workspace.write(directory / f"stable-{i:02d}.log", b"unchanged")
    before = sources(workspace)
    first = scan(workspace, exe)
    require(first["files"] == 301 and delta(workspace, exe, first, "status") is None,
            "The reindexed scope inherited a removed checkpoint or wrong file count")
    saves, compares = [], []
    saved = delta(workspace, exe, first, "save", name="Warm-up")
    for i in range(SAMPLES):
        saved = delta(workspace, exe, first, "save", saved, name=f"Build {i:02d}", samples=saves)
    require(sources(workspace) == before, "Saving checkpoints changed a generated source")
    expected = []
    for size, directory in enumerate(directories, start=1):
        for i in range(12):
            path = directory / f"added-{i:02d}.log"
            workspace.write(path, b"x" * size)
            expected.append((path.relative_to(root).as_posix(), None, size))
    growth = [{"directory": directory.name, "bytes": size * 12}
              for size, directory in enumerate(directories, start=1)]
    after = sources(workspace)
    latest = scan(workspace, exe)
    report = delta(workspace, exe, latest, "compare", saved)
    rows = [(Path(row["path"]).as_posix(), row["before"], row["after"]) for row in report["rows"]]
    require(report["total"] == report["added"] == 300 and report["unchanged"] == 301
            and rows == expected[:200] and all(row["kind"] == "added" for row in report["rows"])
            and report["growth"] == growth[::-1][:20]
            and report["net_bytes"] == sum(group["bytes"] for group in growth),
            "Bounded details or growth ranking changed the full totals or row order")
    for _ in range(SAMPLES):
        require(delta(workspace, exe, latest, "compare", saved, samples=compares) == report,
                "Repeated cached comparison changed without a committed refresh")
    require(sources(workspace) == after, "Repeated comparison altered a generated source")
    workspace.report["checks"]["bounded"] = dict(
        first_files=first["files"], latest_files=latest["files"], added=report["added"],
        rows=len(rows), growth_directories=len(report["growth"]), net_logical_bytes=report["net_bytes"],
        save=summarize(saves), compare=summarize(compares),
        db_allocated_bytes=fixture.allocation_bytes(workspace.db),
    )
    workspace.report["samples"] = dict(save=saves, compare=compares)
    batch_effects(workspace, exe, saved, latest)


def batch_effects(workspace, exe, baseline, previous):
    """Relate real, checked PNG publications to an explicit checkpoint. No private tokens in reports."""
    batch = SimpleNamespace(**runpy.run_path(str(BATCH)))
    root = workspace.source
    run = secrets.token_hex(32)

    def publish(name, folder=root):
        source = workspace.outside / (name + ".webp")
        workspace.write(source, batch.RGBA)
        params = dict(source=str(source), folder=str(folder), action="preview", compression="balanced")
        preview, _ = batch.invoke(workspace, exe, params)
        require(preview["status"] == "ready", "Missing Batch preview")
        item, _ = batch.invoke(workspace, exe, dict(params, action="convert", expected=preview["expected"], run=run))
        png = folder / (name + ".png")
        workspace.owned(png)
        workspace.files[png] = fixture.identity(png, False)
        require(item["status"] == "verified" and Path(item["output"]) == png and item["reference"]
                and batch.read_png(png.read_bytes(), 256, 128, 4) == batch.stripes(4)
                and source.read_bytes() == batch.RGBA, "Independent publication witness failed")
        return png, item["reference"]

    good, first = publish("z-verified-Ω")
    swapped, second = publish("z-replaced")
    changed, third = publish("z-changed")
    aliased, fourth = publish("z-link")
    _, elsewhere = publish("z-other", root / "group-01")
    references = [first, second, third, fourth]
    request = dict(run=run, references=references)
    # No later indexed observation yet. A receipt must not label a previous scan.
    delta(workspace, exe, previous, "compare_batch", baseline, batch=request, reject=True)
    saved = workspace.outside / "original.png"
    workspace.move(swapped, saved)
    workspace.write(swapped, saved.read_bytes())
    workspace.overwrite(changed, b"external edit")
    workspace.hardlink(aliased, root / "z-alias.png")
    before = sources(workspace)
    latest = scan(workspace, exe)
    plain = delta(workspace, exe, latest, "compare", baseline)
    require("batch" not in plain and plain["total"] == 306 and plain["uncertain"] == 2 and
            all(item["path"] != good.name for item in plain["rows"]), "Lost the bounded ordinary comparison")
    measured = []
    result = delta(workspace, exe, latest, "compare_batch", baseline, batch=request, samples=measured)
    binding = hashlib.sha256("\n".join([run, *references]).encode("ascii")).hexdigest()
    require(result.pop("batch") == dict(binding=binding, saved=4, matched=[good.name], unmatched=3,
                                        unattributed=305) and result == plain,
            "A replacement, edit, alias or concurrent change was attributed to Batch")
    rejected = [None, dict(request, run=secrets.token_hex(32)), dict(request, references=[]),
                dict(request, references=[first, first]), dict(request, references=[first, elsewhere]),
                dict(request, references=[first, second[:-2]]), dict(request, references=references * 5)]
    for invalid in rejected:
        delta(workspace, exe, latest, "compare_batch", baseline, batch=invalid, reject=True)
    delta(workspace, exe, latest, "compare", baseline, batch=request, reject=True)
    delta(workspace, exe, latest, "save", baseline, name="Unexpected", batch=request, reject=True)
    require(delta(workspace, exe, latest, "status") == baseline and sources(workspace) == before,
            "A comparison changed the checkpoint or a generated object")
    require(workspace.junction(workspace.outside, root / "skipped"), "Missing partial coverage witness")
    partial_before = sources(workspace)
    partial = scan(workspace, exe, "partial")
    uncertain = delta(workspace, exe, partial, "compare_batch", baseline, batch=request)
    require(uncertain["batch"] == dict(binding=binding, saved=4, matched=[], unmatched=4,
                                         unattributed=uncertain["total"]) and sources(workspace) == partial_before,
            "Partial coverage was used as proof or changed a generated object")
    workspace.report["checks"]["batch_effects"] = dict(
        matched=1, unmatched=3, unattributed=305, partial_matches=0, refused=len(rejected) + 3,
        checkpoint_preserved=True, sources_preserved=True, beyond_page=True, single_sample=measured[0])
    indexed_transfer(workspace, exe, good, aliased)


def indexed_transfer(workspace, exe, png, alias):
    shelf = SimpleNamespace(**runpy.run_path(str(INVENTORY)))
    folder = workspace.profile / "ReflexCore" / "Shelf"
    owner = secrets.token_hex(32)
    current = scan(workspace, exe, "partial")

    def selection(path):
        result = fixture.page(workspace, exe, current, dict(name=path.name, exact=True))["result"]
        require(result["total"] == 1 and result["rows"][0]["path"] == str(path),
                "Could not locate the generated search result")
        row = result["rows"][0]
        fields = ("id", "path", "file_id", "volume_id", "size_bytes", "created_utc_ms", "modified_utc_ms", "attributes")
        return dict(scope=current["id"], generation=current["generation"], **{key: row[key] for key in fields})

    def submit(action, **args):
        return shelf.invoke(workspace, exe, dict(owner=owner, action=action, **args))

    try:
        snapshot, _ = submit("create", name="Indexed test", revision=0)
        target = snapshot["collections"][0]["id"]
        request = selection(png)
        original = sources(workspace)
        current = scan(workspace, exe, "partial")
        fresh = selection(png)
        attempts = [request, selection(alias), dict(fresh, id=fresh["id"] + 1),
                    dict(fresh, volume_id="0" * 16), dict(fresh, file_id="0" * 32),
                    dict(fresh, path=str(workspace.outside / "original.png")),
                    dict(fresh, size_bytes=fresh["size_bytes"] + 1),
                    dict(fresh, modified_utc_ms=fresh["modified_utc_ms"] - 1)]
        for stale in attempts:
            response, _ = submit("indexed", revision=snapshot["revision"], id=target, selection=stale)
            require(response["status"] == "unavailable", "Unproven indexed selection was accepted")
        require(submit("list")[0] == snapshot, "Refusal changed the collection")
        result, costs = submit("indexed", revision=snapshot["revision"], id=target, selection=fresh)
        require(result["status"] == "ok" and result["revision"] == snapshot["revision"] + 1,
                "Fresh selection was not accepted")
        items = result["collections"][0]["items"]
        require(len(items) == 1 and items[0]["path"] == str(png) and items[0]["bytes"] == png.stat().st_size
                and submit("check", revision=result["revision"], id=target, item=items[0]["id"])[0] == result
                and sources(workspace) == original, "Transfer readback or source preservation failed")
        old = workspace.outside / "transferred.png"
        workspace.move(png, old)
        workspace.write(png, old.read_bytes())
        swapped = sources(workspace)
        require(submit("indexed", revision=result["revision"], id=target, selection=fresh)[0]["status"] == "unavailable"
                and submit("check", revision=result["revision"], id=target, item=items[0]["id"])[0]["status"] == "unavailable"
                and submit("list")[0] == result and sources(workspace) == swapped,
                "Same-byte replacement inherited selection or receipt identity")
        workspace.report["checks"]["indexed_transfer"] = dict(added=1, refused=len(attempts) + 2,
            sources_preserved=True, new_generation_required=True, replacement_refused=True, single_sample=costs)
    finally:
        if folder.exists():
            workspace.directories[folder] = fixture.identity(folder, True)
            for path, st in fixture.nodes(folder):
                require(path.parent == folder and stat.S_ISREG(st.st_mode) and st.st_nlink == 1 and
                        re.fullmatch(r"inventory(?:-observe)?\.lock|inventory-[01]\.bin|\.pending-[012]\.bin", path.name),
                        "Unexpected Shelf artifact")
                workspace.files[path] = fixture.identity(path, False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    exe = parser.parse_args().exe.resolve(strict=True)
    require(os.name == "nt" and exe.name.lower() == "reflexcore.exe", "Supply the Windows runtime")
    workspace = fixture.Workspace()
    print(f"Owned test root: {workspace.root}\nQualification receipt: {workspace.report_path}", flush=True)
    try:
        require_ntfs(workspace.root)
        workspace.report.update(
            schema="reflexcore.file_intelligence.delta_qualification.v1",
            binary_sha256=fixture.sha256(exe), harness_sha256=fixture.sha256(Path(__file__).resolve()),
            dependencies={p.name: fixture.sha256(p.resolve()) for p in (LIVE, live.HARNESS, BATCH, INVENTORY)},
            boundary="Each sample launches a fresh files delta process against cached NTFS observations. "
                     "One warm-up per action. Save replaces the prior checkpoint. Compare includes bounded "
                     "stdout. Scans and independent verification excluded. CPU is process time. Peak working "
                     "set includes mapped pages. Transfer bytes include pipes and cache.",
        )
        changes(workspace, exe)
        bounded(workspace, exe)
        workspace.report["status"] = "passed"
    except BaseException as error:
        workspace.report.update(status="failed", failure=dict(type=type(error).__name__, message=str(error)))
        raise
    finally:
        workspace.persist()
        try:
            fixture.owned_worker_shutdown(workspace)
            workspace.cleanup()
        except BaseException as error:
            workspace.report["cleanup"] = dict(removed=False, reason=str(error), retained=str(workspace.root))
            raise
        finally:
            workspace.persist()
    print(json.dumps(workspace.report["checks"], indent=2))


if __name__ == "__main__":
    main()
