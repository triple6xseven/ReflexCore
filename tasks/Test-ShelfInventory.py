"""Exercise Shelf inventory with isolated Windows profiles and generated files. Python 3.12+."""

import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import secrets
import stat
import subprocess
from threading import Barrier
from time import perf_counter
from types import SimpleNamespace


batch = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-ReflexBatch.py"))))
fixture, require = batch.fixture, batch.require
DAY_MS = 86_400_000
PNG_NAME = "Batch résumé.png"
BOUND_NAME = "Shelf selection Ω.png"


def register_outputs(workspace):
    """Admit only known runtime outputs, including interrupted writes, to the cleanup ledger."""
    workspace.verify_root()
    root = workspace.profile / "ReflexCore"
    shelf = root / "Shelf"
    for folder in (workspace.profile, workspace.outside):
        require(fixture.identity(folder, True) == workspace.directories[folder], "Fixture folder changed")
        for path, st in fixture.nodes(folder):
            workspace.owned(path)
            if path in (root, shelf):
                pin = fixture.identity(path, True)
                require(workspace.directories.setdefault(path, pin) == pin, "Store directory changed")
                continue
            if path.parent == workspace.outside and path in workspace.files:
                require(workspace.files[path] == fixture.identity(path, False), "Batch file changed identity")
                continue
            known = (path.parent == shelf and re.fullmatch(
                r"inventory(?:-observe)?\.lock|inventory-[01]\.bin|\.pending-[012]\.bin", path.name))
            if path.parent == workspace.outside:
                known = path.name in (PNG_NAME, BOUND_NAME) or re.fullmatch(r"\.reflex-batch-[0-9a-f]{56}\.partial", path.name)
            require(known and stat.S_ISREG(st.st_mode) and st.st_nlink == 1, "Unrecognized runtime output")
            workspace.files[path] = fixture.identity(path, False)
    return shelf


def convert(workspace, exe, run):
    source = workspace.source / Path(PNG_NAME).with_suffix(".webp")
    png = workspace.outside / PNG_NAME
    workspace.write(source, batch.RGBA)
    before = fixture.source_witness(workspace.source)
    job = dict(action="preview", source=str(source), folder=str(workspace.outside), compression="balanced")
    preview, _ = batch.invoke(workspace, exe, job)
    require(preview["status"] == "ready" and not png.exists(), "Batch preview failed")
    start = batch.windows_utc_ms()
    saved, _ = batch.invoke(workspace, exe, dict(job, action="convert", expected=preview["expected"], run=run))
    end = batch.windows_utc_ms()
    register_outputs(workspace)
    digest = fixture.sha256(png)
    require(saved["status"] == "verified" and Path(saved["output"]) == png and saved["sha256"] == digest
            and batch.read_png(png.read_bytes(), 256, 128, 4) == batch.stripes(4)
            and fixture.source_witness(workspace.source) == before, "Batch independent verification failed")
    ref = saved["reference"]
    inspected, _ = batch.invoke(workspace, exe, dict(run=run, reference=ref), inspect=True)
    observed = inspected["observed_utc_ms"]
    workspace.report["checks"]["publication_utc_ms"] = [start, observed, end]
    require(start <= observed <= end, f"PNG outside publication window: {start} <= {observed} <= {end}")
    require(inspected == dict(
        status="verified", output=str(png), sha256=digest, output_bytes=png.stat().st_size,
        observed_utc_ms=observed, expires_utc_ms=observed + DAY_MS), "Unexpected original PNG receipt")
    workspace.report["checks"].update(png_sha256=digest, png_bytes=png.stat().st_size)
    return png, ref, observed


def invoke(workspace, exe, request, barrier=None):
    wire = json.dumps(request, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    env = os.environ | dict.fromkeys(("LOCALAPPDATA", "APPDATA", "TEMP", "TMP"), str(workspace.profile))
    env.pop("REFLEXCORE_QUEUE_MANIFEST", None)
    if request.get("action") == "indexed":
        workspace.verify_root()
        require(workspace.profile.is_relative_to(workspace.root), "Expected an owned disposable index")
        env.pop("REFLEXCORE_FILE_INTELLIGENCE_DISABLED", None)
    start = perf_counter()
    with subprocess.Popen([str(exe), "shelf", "inventory"], cwd=workspace.profile, env=env,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          creationflags=subprocess.CREATE_NO_WINDOW) as child:
        workspace.active_workers.add(child)
        try:
            if barrier:
                barrier.wait(timeout=10)
            raw, error = child.communicate(wire, timeout=30)
            costs = dict(process_ms=(perf_counter() - start) * 1000, **fixture.sample_worker(child))
            require(child.returncode == 0 and not error and 0 < len(raw) <= 1 << 20,
                    f"Inventory transport failed, exit {child.returncode}")
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=5)
            workspace.active_workers.discard(child)
    result = json.loads(raw.decode("utf-8"), object_pairs_hook=batch.unique_fields)
    if request.get("action") == "thumbnail" and result.get("status") == "preview":
        require(set(result) == {"status", "id", "item", "revision", "expires_utc_ms", "width", "height",
                                "source_width", "source_height", "pbgra"} and len(raw) < 160 * 1024
                and all(result[k] == request[k] for k in ("id", "item", "revision"))
                and request["owner"] not in json.dumps(result), "Thumbnail leaked data or targeted another item")
        return result, costs
    require(set(result) == {"status", "revision", "collections"} and type(result["revision"]) is int
            and result["status"] in ("ok", "invalid", "conflict", "limit", "missing", "busy", "unavailable", "unsupported")
            and isinstance(result["collections"], list), "Unexpected Shelf envelope")
    if result["status"] != "ok":
        require(result["revision"] == 0 and result["collections"] == [], "Failure leaked inventory data")
    return result, costs


def check_id(value):
    require(re.fullmatch("[0-9a-f]{32}", value), "Expected an opaque Shelf ID")
    return value


def check_collection(collection, name):
    require(collection == dict(name=name, id=check_id(collection["id"]), items=[]),
            "Expected one new empty collection")
    return collection["id"]


def measure(workspace, exe, owner, snapshot, item, private):
    checks = workspace.report["checks"]
    shelf = register_outputs(workspace)
    before = fixture.source_witness(shelf)
    files = list(shelf.iterdir())
    allocations = [fixture.allocation_bytes(path) for path in files]
    require(all(size is not None for size in allocations), "Shelf disk allocation unavailable")
    checks["store"] = dict(logical_bytes=sum(path.stat().st_size for path in files),
                           allocated_bytes=sum(allocations), files=len(files))
    for path in files:
        raw = path.read_bytes()
        require(not any(text.encode(enc) in raw for text in private for enc in ("utf-8", "utf-16le")),
                "Private Shelf data found in plaintext")
    samples = workspace.report["samples"] = {"list": [], "check": [], "thumbnail": []}
    [original] = [row for c in snapshot["collections"] for row in c["items"] if row["id"] == item["item"]]
    for pair in range(22):
        for action, rows in samples.items():
            selection = dict(owner=owner, revision=snapshot["revision"], **item)
            if action == "thumbnail":
                pixels, metrics = check_image(workspace, exe, selection, original, 256, 128)
                require(hashlib.sha256(pixels).hexdigest() == checks["png_preview"]["pixel_digest"],
                        "Preview no longer matched the admitted item")
            else:
                request = dict(action=action, **(selection if action == "check" else {"owner": owner}))
                result, metrics = invoke(workspace, exe, request)
                require(result == snapshot, f"{action} failed to return the same inventory")
            if pair:
                rows.append(metrics)
    for action, rows in samples.items():
        require(all(row["peak_working_set_bytes"] for row in rows), "Worker memory counters unavailable")
        checks[action] = {key: fixture.percentile([row[key] for row in rows])
                          for key in rows[0] if all(row[key] is not None for row in rows)}
    require(before == fixture.source_witness(shelf), "Read-only commands changed the store")
    workspace.persist()


def check_image(workspace, exe, key, item, width, height):
    preview, costs = invoke(workspace, exe, dict(action="thumbnail", **key))
    require(preview["status"] == "preview" and preview["expires_utc_ms"] == item["expires_utc_ms"]
            and (preview["source_width"], preview["source_height"]) == (width, height),
            "Thumbnail was not bound to the selected source")
    pixels = base64.b64decode(preview["pbgra"], validate=True)
    if width == 256:
        require((preview["width"], preview["height"]) == (224, 112), "Wrong downscaled dimensions")
        src = batch.stripes(4)
        # Independent points where a complete source pixel maps to one output pixel.
        for x, y in ((0, 0), (1, 0), (2, 0), (3, 0), (5, 5), (8, 8), (220, 110)):
            offset = 4 * (y * 128 // 112 * width + x * 256 // 224)
            r, g, b, a = src[offset:offset+4]
            expected = bytes(round(c * a / 255) for c in (b, g, r, 255))
            target = 4 * (y * 224 + x)
            require(pixels[target:target+4] == expected, "Thumbnail color or alpha mismatch")
    else:
        require((preview["width"], preview["height"]) == (width, height), "Unexpected upscaling")
    require(len(pixels) == preview["width"] * preview["height"] * 4, "Unexpected pixel payload")
    return pixels, costs


def check_local_previews(workspace, exe, webp, webp_key):
    media = runpy.run_path(str(Path(__file__).with_name("Test-BrowserMediaRecovery.py")))
    jpeg = media["jpeg_sample"]()
    files = [("RGB.jpg", jpeg), ("cut.jpeg", jpeg[:72]), ("wrong.webp", jpeg),
             ("trailing.png", media["png"]((10, 20, 30)) + b"trailing"), ("sample.txt", b"no")]
    refused = files[1:]
    files.append(("four-three.png", media["png"]((10, 20, 30), 640, 480)))
    for name, data in files:
        workspace.write(workspace.source / name, data)
    secret = secrets.token_hex(32)
    created, _ = invoke(workspace, exe, dict(action="create", owner=secret, revision=0, name="Preview"))
    cid = created["collections"][0]["id"]
    group, _ = invoke(workspace, exe, dict(action="add", owner=secret, revision=1, id=cid,
                                          paths=[str(workspace.source / name) for name, _ in files]))
    items = {Path(it["path"]).name: it for it in group["collections"][0]["items"]}
    def select(name):
        return dict(owner=secret, revision=2, id=cid, item=items[name]["id"])
    before = fixture.source_witness(workspace.source), fixture.source_witness(workspace.profile)
    jpeg_pixels, jpeg_cost = check_image(workspace, exe, select("RGB.jpg"), items["RGB.jpg"], 64, 32)
    # Windows GDI+ independently reads R48 G149 B191. Allow integer rounding across JPEG decoders.
    require(all(abs(v - (191, 149, 48, 255)[i % 4]) <= 2 for i, v in enumerate(jpeg_pixels)), "JPEG mismatch")
    original, webp_cost = check_image(workspace, exe, webp_key, webp, 256, 128)
    require(hashlib.sha256(original).hexdigest() == workspace.report["checks"]["png_preview"]["pixel_digest"],
            "The same image decoded differently from verified Batch PNG and WebP")
    # A 213×160 preview used to exceed the 160 KiB response limit.
    photo, _ = invoke(workspace, exe, dict(action="thumbnail", **select("four-three.png")))
    require(photo["status"] == "preview" and (photo["source_width"], photo["source_height"]) == (640, 480)
            and (photo["width"], photo["height"]) == (201, 151)
            and base64.b64decode(photo["pbgra"], validate=True) == bytes((30, 20, 10, 255)) * (201 * 151),
            "Shelf 4:3 thumbnail exceeded its wire budget or changed pixels")
    cases = [select(name) for name, _ in refused]
    cases += [dict(webp_key, owner=secret), dict(webp_key, revision=1), dict(webp_key, item=items["RGB.jpg"]["id"])]
    for case in cases:
        denied, _ = invoke(workspace, exe, dict(action="thumbnail", **case))
        require(denied["status"] in ("unavailable", "conflict", "unsupported"), "Unsafe thumbnail returned")
    require(before == (fixture.source_witness(workspace.source), fixture.source_witness(workspace.profile)),
            "Preview changed source or inventory")
    workspace.report["checks"]["local_previews"] = dict(webp=webp_cost, jpeg=jpeg_cost, preserved=True,
                                                        refused=len(cases), max_response_bytes=160 * 1024)


def check_batch_input(workspace, exe):
    """A previous preview cannot authorize a different object, input route or collection."""
    secret = secrets.token_hex(32)
    original = workspace.source / Path(BOUND_NAME).with_suffix(".webp")
    moved = workspace.source / "held.webp"
    output = workspace.outside / BOUND_NAME
    workspace.write(original, batch.RGBA)

    def update(action, revision, **args):
        state, _ = invoke(workspace, exe, dict(owner=secret, action=action, revision=revision, **args))
        require(state["status"] == "ok" and state["revision"] == revision + 1, "Failed to prepare item")
        return state

    cid = update("create", 0, name="Batch inputs")["collections"][0]["id"]

    def add(revision):
        saved = update("add", revision, id=cid, paths=[str(original)])
        [item] = saved["collections"][0]["items"]
        return dict(owner=secret, revision=saved["revision"], id=cid, item=item["id"])

    def request(source, expected=None, status="failed"):
        job = dict(action="preview", source=source, folder=str(workspace.outside), compression="fast")
        if expected is not None:
            job.update(action="convert", expected=expected)
        reply, cost = batch.invoke(workspace, exe, job)
        require(reply["status"] == status and secret not in json.dumps(reply), "Incorrect bound Batch result")
        if status != "verified":
            require(not output.exists() and not list(workspace.outside.glob(".reflex-batch-*.partial")),
                    "Preview or refusal published output or leaked a partial")
        return reply, cost

    chosen = add(1)
    state, _ = invoke(workspace, exe, dict(owner=secret, action="list"))
    check_local_previews(workspace, exe, state["collections"][0]["items"][0], chosen)
    direct, _ = request(str(original), status="ready")
    preview, _ = request(chosen, status="ready")
    token = preview["expected"]
    require(token != direct["expected"], "No route binding")
    request(str(original), token)
    request(chosen, direct["expected"])
    request(dict(chosen, owner=secrets.token_hex(32)))
    request(dict(chosen, path=str(original)))
    request(dict(chosen, revision=3))
    workspace.move(original, moved)
    workspace.write(original, batch.RGBA)
    require(workspace.files[original] != workspace.files[moved], "Same-byte replacement has the original ID")
    denied, _ = invoke(workspace, exe, dict(action="thumbnail", **chosen))
    require(denied["status"] == "unavailable", "Returned preview of a replacement file")
    request(chosen)
    request(chosen, token)
    workspace.delete(original)
    workspace.move(moved, original)
    update("remove", 2, id=cid, item=chosen["item"])
    denied, _ = invoke(workspace, exe, dict(action="thumbnail", **chosen))
    require(denied["status"] == "conflict", "Revoked thumbnail remained available")
    request(chosen, token)
    fresh = add(3)
    request(dict(chosen, revision=fresh["revision"]))
    request(fresh, token)
    baseline = fixture.source_witness(workspace.source)
    confirmed, first = request(fresh, status="ready")
    saved, conversion = request(fresh, confirmed["expected"], "verified")
    register_outputs(workspace)
    require(saved["sha256"] == fixture.sha256(output) and saved["output"] == str(output)
            and batch.read_png(output.read_bytes(), 256, 128, 4) == batch.stripes(4)
            and baseline == fixture.source_witness(workspace.source), "Shelf output failed independent readback")
    workspace.report["checks"]["batch_input"] = dict(verified=True, refused=10,
        preview_ms=first["process_ms"], conversion_ms=conversion["process_ms"], preserved=True)


def qualify(workspace, exe):
    checks = workspace.report["checks"]
    refusals = checks["refusals"] = {}
    owner, recipient, run = (secrets.token_hex(32) for _ in range(3))
    png, reference, observed = convert(workspace, exe, run)
    paths = [workspace.source / f"Draft Ω-{i:02}.txt" for i in range(32)]
    for i, path in enumerate(paths):
        workspace.write(path, bytes([i]) * (i * 13))
    denied = [workspace.source, workspace.source / "absent.txt", workspace.source / ".env.local"]
    workspace.write(denied[-1], b"Generated blocked file")
    junction = workspace.source / "redirect"
    if workspace.junction(workspace.outside, junction):
        denied.append(junction / PNG_NAME)
        checks["junction_fixture"] = dict(available=True)
    baseline = fixture.source_witness(workspace.source), fixture.source_witness(workspace.outside)
    checks["files_sha256"] = hashlib.sha256(b"".join(bytes.fromhex(fixture.sha256(p)) for p in paths)).hexdigest()

    def call(action, revision=None, *, who=owner, expect="ok", **args):
        if revision is not None:
            args["revision"] = revision
        reply, _ = invoke(workspace, exe, dict(action=action, owner=who, **args))
        require(reply["status"] == expect, f"{action} expected {expect}, got {reply['status']}")
        if expect != "ok":
            refusals[expect] = refusals.get(expect, 0) + 1
        elif revision is not None:
            require(reply["revision"] == revision + (action != "check"), "Incorrect owner revision")
        return reply

    empty = dict(status="ok", collections=[], revision=0)
    require(call("list") == empty, "New inventory was not empty")
    call("list", who="0" * 64, expect="invalid")
    call("list", extra=True, expect="invalid")
    call("list", extra="x" * (256 << 10), expect="limit")
    call("create", name="No revision", expect="invalid")
    call("create", -1, name="Negative revision", expect="invalid")
    for name in (" ", "x" * 49):
        call("create", 0, name=name, expect="invalid")
    name = "Shelf résumé"
    created = call("create", 0, name=name)
    [collection] = created["collections"]
    cid = check_collection(collection, name)
    call("create", 1, name=name.upper(), expect="invalid")
    call("drop", 0, id=cid, expect="conflict")
    call("drop", 1, id=cid[:-1], expect="invalid")
    call("add", 1, id=cid, paths=[], expect="invalid")
    call("add", 1, id=cid, paths=list(map(str, paths[:17])), expect="limit")
    call("add", 1, id=cid, paths=[str(paths[1])] * 2, expect="invalid")
    for bad_path in denied:
        call("add", 1, id=cid, paths=[str(paths[1]), str(bad_path)], expect="unavailable")
    oversized = workspace.source / "oversized.bin"
    workspace.write(oversized, b"")
    with oversized.open("r+b") as stream:
        stream.truncate((64 << 20) + 1)
    call("add", 1, id=cid, paths=[str(oversized)], expect="limit")
    workspace.delete(oversized)
    call("import", 1, id=cid, references=[reference], run=owner, expect="invalid")
    call("import", 1, id=cid, references=[reference], run=recipient, expect="unavailable")
    call("import", 1, id=cid, references=[reference, reference[:-2]], run=run, expect="unavailable")
    require(call("list") == created, "Refused requests partially changed inventory")
    imported = call("import", 1, id=cid, references=[reference], run=run)
    [imported_item] = imported["collections"][0]["items"]
    pixels, cost = check_image(workspace, exe, dict(owner=owner, id=cid, revision=2, item=imported_item["id"]),
                               imported_item, 256, 128)
    checks["png_preview"] = dict(pixel_digest=hashlib.sha256(pixels).hexdigest(), **cost)
    selected = dict(id=cid, item=check_id(imported_item["id"]))
    require(imported_item == dict(id=selected["item"], path=str(png), bytes=png.stat().st_size,
            kind="batch_png", observed_utc_ms=observed, expires_utc_ms=observed + DAY_MS),
            "Import altered the original PNG identity or lifetime")
    call("add", 2, id=cid, paths=[str(png)], expect="invalid")
    first_start = batch.windows_utc_ms()
    call("add", 2, id=cid, paths=list(map(str, paths[:16])))
    first_end = batch.windows_utc_ms()
    moved = workspace.source / "another.txt"
    workspace.move(paths[1], moved)
    call("add", 3, id=cid, paths=[str(moved)], expect="invalid")
    workspace.write(paths[1], moved.read_bytes())
    call("add", 3, id=cid, paths=[str(paths[1])], expect="invalid")
    workspace.delete(paths[1])
    workspace.move(moved, paths[1])
    second_start = batch.windows_utc_ms()
    full = call("add", 3, id=cid, paths=list(map(str, paths[16:31])))
    end = batch.windows_utc_ms()
    require(first_start <= first_end <= second_start <= end, "Non-monotonic UTC between additions")
    [current] = full["collections"]
    items = {item["path"]: item for item in current["items"]}
    require(current == dict(name=name, id=cid, items=current["items"]) and items[str(png)] == imported_item
            and len(current["items"]) == len(items) == len({row["id"] for row in items.values()}) == 32,
            "Inventory lost or duplicated items")
    for index, path in enumerate(paths[:31]):
        row = items[str(path)]
        issued, expires = row["observed_utc_ms"], row["expires_utc_ms"]
        start, stop = (first_start, first_end) if index < 16 else (second_start, end)
        require(start <= issued <= stop, f"Item {index} outside addition window: {start} <= {issued} <= {stop}")
        require(end < expires <= issued + DAY_MS
                and row == dict(id=check_id(row["id"]), path=str(path), kind="file", bytes=path.stat().st_size,
                                observed_utc_ms=issued, expires_utc_ms=expires), "File receipt mismatch")
    call("add", 4, id=cid, paths=[str(paths[31])], expect="limit")
    measure(workspace, exe, owner, full, selected, (owner, run, reference, name, PNG_NAME, str(paths[1])))

    require(call("list", who=recipient) == empty, "Recipient inherited owner data")
    for action in ("check", "remove"):
        call(action, 0, who=recipient, expect="missing", **selected)
    shared = dict(**selected, target=recipient, name="Shared result")
    call("share", 4, **selected, target=owner, name="Self", expect="invalid")
    sent = call("share", 4, **shared)
    require(sent == dict(full, revision=5), "Sharing changed source items")
    received = call("list", who=recipient)
    [group] = received["collections"]
    [copy] = group["items"]
    target = dict(id=check_id(group["id"]), item=check_id(copy["id"]))
    require(received["revision"] == 1 and group == dict(id=target["id"], name=shared["name"], items=[copy])
            and target["id"] != cid and target["item"] != selected["item"]
            and copy == dict(imported_item, id=target["item"])
            and call("check", 1, who=recipient, **target) == received, "Incorrect recipient scope or lease")
    call("check", 4, expect="conflict", **selected)
    call("share", 5, expect="invalid", **shared)
    require(baseline == (fixture.source_witness(workspace.source), fixture.source_witness(workspace.outside)),
            "Inventory operation changed selected files")

    previous = workspace.outside / "previous.png"
    workspace.move(png, previous)
    call("check", 5, expect="unavailable", **selected)
    workspace.write(png, previous.read_bytes())
    require(workspace.files[png] != workspace.files[previous], "Expected distinct PNG identities")
    call("check", 1, who=recipient, expect="unavailable", **target)
    call("share", 5, expect="unavailable", **dict(shared, name="Stale"))
    workspace.delete(png)
    workspace.move(previous, png)
    require(call("check", 5, **selected) == sent and call("list", who=recipient) == received,
            "A stale check or failed share changed inventory")

    file = paths[1]
    chosen = dict(id=cid, item=items[str(file)]["id"])
    alias = workspace.source / "alias.txt"
    workspace.hardlink(file, alias)
    call("check", 5, expect="unavailable", **chosen)
    call("add", 1, who=recipient, id=target["id"], paths=[str(alias)], expect="unavailable")
    workspace.delete(alias)
    require(call("check", 5, **chosen) == sent, "Single-link file did not recover")
    meta = file.stat()
    previous_hash = fixture.sha256(file)
    workspace.overwrite(file, b"x" * meta.st_size)
    os.utime(file, ns=(meta.st_atime_ns, meta.st_mtime_ns))
    require(file.stat().st_mtime_ns == meta.st_mtime_ns and fixture.sha256(file) != previous_hash,
            "Content-only change failed")
    call("check", 5, expect="unavailable", **chosen)
    require(call("list") == sent, "List lost last-observed metadata")
    before = fixture.source_witness(workspace.source), fixture.source_witness(workspace.outside)
    removed = call("remove", 5, **chosen)
    require(removed == dict(sent, revision=6, collections=[dict(current, items=[
        row for row in current["items"] if row["id"] != chosen["item"]])]), "Wrong item removed")
    require(call("drop", 6, id=cid) == dict(empty, revision=7)
            and call("check", 1, who=recipient, **target) == received, "Drop affected shared reference")
    require(before == (fixture.source_witness(workspace.source), fixture.source_witness(workspace.outside)),
            "Removal changed user files")

    gate = Barrier(2)
    contenders = ("First", "Second")
    with ThreadPoolExecutor(max_workers=2) as pool:
        races = [pool.submit(invoke, workspace, exe, dict(action="create", owner=owner, revision=7, name=n),
                             gate) for n in contenders]
        replies = [future.result()[0] for future in races]
    statuses = [reply["status"] for reply in replies]
    require(statuses.count("ok") == 1 and set(statuses) <= {"ok", "conflict", "busy"},
            "Concurrent writes did not produce exactly one winner")
    checks["concurrent"] = statuses
    winner = statuses.index("ok")
    persisted = call("list")
    require(persisted == replies[winner] and persisted["revision"] == 8, "Revision lost across restart")
    [won] = persisted["collections"]
    check_collection(won, contenders[winner])
    for index in range(15):
        last = call("create", 8 + index, name=f"Collection {index}")
    call("create", 23, name="Overflow", expect="limit")
    require(len(last["collections"]) == 16 and call("list") == last and call("list", who=recipient) == received,
            "Quota failure changed either owner")

    check_batch_input(workspace, exe)
    require(call("list") == last and call("list", who=recipient) == received, "Batch affected an unrelated task")
    shelf = register_outputs(workspace)
    with (shelf / "inventory.lock").open("rb"):
        call("list", expect="busy")
    [store] = shelf.glob("inventory-*.bin")
    saved = workspace.root / "previous-store.bin"
    workspace.move(store, saved)
    workspace.write(store, saved.read_bytes())
    require(workspace.files[store] != workspace.files[saved], "Store replacement reused identity")
    call("list", expect="unavailable")
    workspace.delete(store)
    workspace.move(saved, store)
    require(call("list") == last, "Original store failed to recover")
    workspace.overwrite(store, store.read_bytes()[:-1])
    corrupt = fixture.source_witness(shelf)
    call("list", expect="unavailable")
    call("create", 0, name="Replacement", expect="unavailable")
    require(fixture.source_witness(shelf) == corrupt, "Corrupt store was rewritten")
    checks.update(isolation=True, explicit_share=True, stale_checks=True, preservation=True, corruption=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runtime", type=Path)
    exe = parser.parse_args().runtime.resolve(strict=True)
    require(os.name == "nt" and exe.name.lower() == "reflexcore.exe", "Supply the Windows runtime")
    workspace = fixture.Workspace()
    try:
        print(f"Owned test root: {workspace.root}\nQualification receipt: {workspace.report_path}", flush=True)
        workspace.report.update(schema="reflexcore.shelf.inventory.qualification.v1",
                                binary_sha256=fixture.sha256(exe), harness_sha256=fixture.sha256(Path(__file__)),
                                method="21 fresh-process list, check and thumbnail sets after one warmup set. "
                                       "31 generated files and one imported 256x128 PNG. Check and preview target the PNG. "
                                       "Launch through pipe readback and exit. Disk excludes directory metadata.")
        workspace.persist()
        qualify(workspace, exe)
        workspace.report["status"] = "passed"
    except BaseException as error:
        workspace.report.update(status="failed", failure=dict(type=type(error).__name__, message=str(error)))
        raise
    finally:
        try:
            fixture.owned_worker_shutdown(workspace)
            register_outputs(workspace)
            workspace.cleanup()
        except BaseException as error:
            workspace.report.update(status="failed", cleanup=dict(removed=False, reason=str(error),
                                                                    retained=str(workspace.root)))
            raise
        finally:
            workspace.persist()
    print(json.dumps(workspace.report["checks"], separators=(",", ":")))


if __name__ == "__main__":
    main()
