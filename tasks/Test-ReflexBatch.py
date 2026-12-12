"""Windows Batch conversion and Shelf reference checks. Python 3.12+, standard library."""
import argparse
from base64 import b64decode
from concurrent.futures import ThreadPoolExecutor
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import secrets
import struct
import subprocess
from time import perf_counter
from types import SimpleNamespace
import zlib

# Reuse the owned scratch ledger and process measurements. No index commands.
fixture = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("Test-FileIntelligence.py"))))
require = fixture.require

# Fixed inputs encoded independently with libwebp 1.6.0. VP8L exact mode retains
# the nonzero RGB of transparent pixels. The VP8 control has constant chroma.
RGBA = b64decode(
    "UklGRlQAAABXRUJQVlA4TEgAAAAv/8AfEB+gkG0ECGX+MlO5h0ZN2wZMCZQ/1H0ICYhpmv9HbCCm"
    "IeZUWH0BPgKfp4EggIRoknUnSSuAI/q/CNNFVx26/9v3vwE=")
RGB = b64decode(
    "UklGRk4AAABXRUJQVlA4TEIAAAAv/8AfAB+gkG0ECGX+MlO5h0ZN2wZMCZQ/1H0ICYhpmv9HbDD/"
    "AR7B5xQIAkiIJll3krQCOKL/izBddNWh+799/xs=")
GRAY = b64decode(
    "UklGRjAAAABXRUJQVlA4ICQAAADQAgCdASogACAAPlEmj0UjoiEUBAA4BQS0gAAlk2gAAP4AAAA=")
ANIMATION = b64decode(
    "UklGRoQAAABXRUJQVlA4WAoAAAACAAAAAAAAAAAAQU5JTQYAAAAAAAAAAABBTk1GKAAAAAAAAAAA"
    "AAAAAAAAAGQAAAJWUDhMDwAAAC8AAAAABxD9j/4HIqL/AQBBTk1GKAAAAAAAAAAAAAAAAAAAAGQA"
    "AABWUDhMEAAAAC8AAAAAB1DA6H//AxHR/wA=")
LARGE = b64decode(
    "UklGRtIAAABXRUJQVlA4TMYAAAAv/8f/AQcQ/Y/+B4QEif+/m4nof8Z//vOf//znP//5z3/+85//"
    "/Oc///nPf/7zn//85z//+c9//vOf//znP//5z3/+85///Oc///nPf/7zn//85z//+c9//vOf//zn"
    "P//5z3/+85///Oc///nPf/7zn//85z//+c9//vOf//znP//5z3/+85///Oc///nPf/7zn//85z//"
    "+c9//vOf//znP//5z3/+85///Oc///nPf/7zn//85z//+c9//vOf//znP//5vwc=")


def stripes(channels):
    colors = [(0, 31, 255, 255), (247, 14, 62, 0), (0, 206, 113, 127), (243, 220, 43, 9)]
    row = b"".join(bytes(color[:channels]) for color in colors)
    return b"".join((row[i:] + row[:i]) * 64 for i in range(0, len(row), channels)) * 32


def read_png(data, width, height, channels):
    """Check CRCs, sRGB and every RGB(A) sample independently of the runtime encoder."""
    require(data.startswith(b"\x89PNG\r\n\x1a\n"), "PNG signature missing")
    offset, compressed, kinds = 8, bytearray(), []
    while offset < len(data):
        size, tag = struct.unpack_from(">I4s", data, offset)
        start = offset + 8
        end = start + size
        payload = data[start:end]
        crc, = struct.unpack_from(">I", data, end)
        require(zlib.crc32(tag + payload) == crc, "PNG chunk CRC mismatch")
        if tag == b"IHDR":
            require(struct.unpack(">IIBBBBB", payload) ==
                    (width, height, 8, 6 if channels == 4 else 2, 0, 0, 0), "PNG header mismatch")
        elif tag == b"sRGB":
            require(payload == b"\0" and not compressed, "Unexpected sRGB intent or placement")
        elif tag == b"IDAT":
            compressed.extend(payload)
        elif tag == b"IEND":
            require(size == 0 and end + 4 == len(data), "Unexpected PNG ending")
        else:
            require(tag in (b"gAMA", b"cHRM"), f"Unexpected chunk {tag!r}")
        kinds.append(tag)
        offset = end + 4
    require(kinds[0] == b"IHDR" and kinds.count(b"IHDR") == kinds.count(b"sRGB") == 1
            and kinds[-1] == b"IEND", "Missing or duplicate PNG chunks")
    stride = width * channels
    limit = (1 + stride) * height
    stream = zlib.decompressobj()
    raw = stream.decompress(compressed, limit + 1)
    require(len(raw) == limit and stream.eof and not stream.unused_data, "Invalid PNG stream")
    previous = bytes(stride)
    pixels = bytearray()
    for pos in range(0, limit, stride + 1):
        method = raw[pos]
        require(method <= 4, "Unknown PNG row filter")
        row = bytearray(raw[pos + 1:pos + 1 + stride])
        for i, value in enumerate(row):
            a = row[i - channels] if i >= channels else 0
            b = previous[i]
            if method == 4:
                c = previous[i - channels] if i >= channels else 0
                p = a + b - c
                predictor = min((a, b, c), key=lambda x: abs(p - x))
            else:
                predictor = (0, a, b, (a + b) // 2)[method]
            row[i] = (value + predictor) & 255
        pixels.extend(row)
        previous = row
    return pixels


def unique_fields(pairs):
    # A second empty field must not hide a path in an earlier field.
    result = dict(pairs)
    require(len(result) == len(pairs), "Duplicate CLI receipt fields")
    return result


def invoke(workspace, exe, request, *, cancel=False, inspect=False):
    command = ("shelf", "inspect") if inspect else ("batch", "webp-png")
    wire = (json.dumps(request) + "\n").encode()
    env = os.environ | dict.fromkeys(("LOCALAPPDATA", "APPDATA", "TEMP", "TMP"), str(workspace.profile))
    # Opt-in replies can exceed the default Windows pipe buffer. Drain in
    # parallel without closing the Batch owner's input before publication.
    limit = 16_384 if "run" in request else 4096
    started = perf_counter()
    with ThreadPoolExecutor(max_workers=1) as pool, subprocess.Popen(
            [str(exe), *command], cwd=workspace.profile, env=env, stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, creationflags=subprocess.CREATE_NO_WINDOW) as child:
        workspace.active_workers.add(child)
        try:
            response = pool.submit(child.stdout.read, limit + 1) if "run" in request else None
            child.stdin.write(wire)
            child.stdin.flush()
            if cancel or inspect:
                child.stdin.close()
            child.wait(timeout=30)
            metrics = {"process_ms": (perf_counter() - started) * 1000, **fixture.sample_worker(child)}
            io = (ctypes.c_ulonglong * 6)()
            if ctypes.windll.kernel32.GetProcessIoCounters(ctypes.c_void_p(int(child._handle)), io):
                metrics.update(read_transfer_bytes=io[3], write_transfer_bytes=io[4])
            raw = response.result(timeout=3) if response else child.stdout.read(limit + 1)
            require(child.returncode == 0 and 0 < len(raw) <= limit and not child.stderr.read(1),
                    f"Unexpected CLI failure, exit {child.returncode}")
            return json.loads(raw, object_pairs_hook=unique_fields), metrics
        finally:
            fixture.owned_worker_shutdown(workspace)


def windows_utc_ms():
    # Python 3.12 time_ns uses a coarser clock on Windows. The end sample
    # can lag the receipt even when taken after process exit. Keep strict bounds.
    filetime = wintypes.FILETIME()
    ctypes.windll.kernel32.GetSystemTimePreciseAsFileTime(ctypes.byref(filetime))
    ticks = (filetime.dwHighDateTime << 32) | filetime.dwLowDateTime
    return (ticks - 116_444_736_000_000_000) // 10_000


def qualify_shelf(workspace, exe, batch):
    """Keep run capabilities and opaque references in memory, never in the evidence."""
    source = workspace.source / "Shelf résumé.WebP"
    output = workspace.outside / source.with_suffix(".png").name
    workspace.write(source, RGBA)
    original = fixture.source_witness(workspace.source)
    preview, _ = batch(source)
    batch(source, "convert", preview["expected"], "small", refusal="preview no longer matches",
          run=secrets.token_hex(32))
    run = secrets.token_hex(32)
    started_ms = windows_utc_ms()
    receipt, _ = batch(source, "convert", preview["expected"], run=run)
    ended_ms = windows_utc_ms()
    reference = receipt["reference"]
    require(re.fullmatch(r"(?:[a-f0-9]{2}){1,4096}", reference), "Missing or invalid Shelf reference")
    png = output.read_bytes()
    require(read_png(png, 256, 128, 4) == stripes(4), "Unexpected Shelf artifact pixels")
    digest = hashlib.sha256(png).hexdigest()
    issued = None
    checks = workspace.report["checks"]["shelf"] = {
        "png_bytes": len(png), "verified_inspections": 0, "redacted_refusals": []}

    def inspect(refusal=None, capability=run, ref=reference):
        nonlocal issued
        before = fixture.source_witness(workspace.outside)
        reply, costs = invoke(workspace, exe, dict(run=capability, reference=ref), inspect=True)
        require(fixture.source_witness(workspace.source) == original
                and fixture.source_witness(workspace.outside) == before,
                "Shelf inspection modified the fixture")
        for key in ("output_bytes", "observed_utc_ms", "expires_utc_ms"):
            require(type(reply.get(key)) is int, "Expected integer Shelf receipt fields")
        if refusal:
            require(reply == dict(status="unavailable", output="", sha256="", output_bytes=0,
                                  observed_utc_ms=0, expires_utc_ms=0),
                    f"Shelf accepted or leaked metadata for {refusal}")
            checks["redacted_refusals"].append(refusal)
        else:
            if issued is None:
                issued = reply["observed_utc_ms"]
                checks["publication_utc_ms"] = [started_ms, issued, ended_ms]
                require(started_ms <= issued <= ended_ms,
                        f"Observation outside the publication window: {started_ms} <= {issued} <= {ended_ms}")
            require(reply == dict(status="verified", output=str(output), sha256=digest, output_bytes=len(png),
                                  observed_utc_ms=issued, expires_utc_ms=issued + 86_400_000),
                    "Shelf artifact identity or lifetime changed")
            checks["verified_inspections"] += 1
        return costs

    inspect()
    samples = workspace.report["shelf_inspect_samples"] = [inspect() for _ in range(21)]
    checks["inspect"] = {key: fixture.percentile([sample[key] for sample in samples])
                         for key in samples[0] if all(sample.get(key) is not None for sample in samples)}
    workspace.persist()
    inspect("different run", capability=secrets.token_hex(32))
    mid = len(reference) // 2
    flipped = format(int(reference[mid], 16) ^ 1, "x")
    inspect("altered reference", ref=reference[:mid] + flipped + reference[mid + 1:])
    inspect("truncated reference", ref=reference[:-2])
    inspect()
    alias = output.with_name("alias.png")
    workspace.hardlink(output, alias)
    inspect("hard link")
    workspace.delete(alias)
    inspect()
    previous = output.with_name("previous.png")
    workspace.move(output, previous)
    inspect("missing")
    workspace.write(output, png)
    require(workspace.files[output] != workspace.files[previous], "Expected distinct identities")
    inspect("byte-identical replacement")
    workspace.delete(output)
    workspace.move(previous, output)
    inspect()
    # Keep identity, length and last-write time. Change just the rendering
    # intent and its CRC so the file is still a valid PNG.
    before = output.stat()
    pos = png.index(b"sRGB")
    chunk = b"sRGB\x01"
    workspace.overwrite(output, png[:pos] + chunk + struct.pack(">I", zlib.crc32(chunk)) + png[pos + 9:])
    os.utime(output, ns=(before.st_atime_ns, before.st_mtime_ns))
    require(output.stat().st_mtime_ns == before.st_mtime_ns and output.stat().st_size == len(png)
            and fixture.sha256(output) != digest, "Edited-output fixture failed")
    inspect("same-size edit")
    require(not any(workspace.profile.iterdir()), "Unexpected profile write during Shelf checks")
    checks["source_preserved"] = True
    workspace.delete(output)
    workspace.delete(source)


def qualify(workspace, exe, shelf_only):
    checks = workspace.report["checks"]
    source, dest = workspace.source, workspace.outside
    last = {}

    def request(path, action="preview", token=None, mode="balanced", refusal=None, cancel=False, run=None,
                *, naming=..., filename=None):
        before = fixture.source_witness(source)
        outputs = fixture.source_witness(dest)
        params = dict(source=str(path), folder=str(dest), action=action, compression=mode)
        if naming is not ...:
            params["naming"] = naming
        if token is not None:
            params["expected"] = token
        if run is not None:
            require(action == "convert", "Only conversion may issue a reference")
            params["run"] = run
        result, costs = invoke(workspace, exe, params, cancel=cancel)
        require(fixture.source_witness(source) == before, "Source tree or metadata changed")
        after = fixture.source_witness(dest)
        png = dest / (filename or path.with_suffix(".png").name)
        if refusal or action == "preview":
            require(outputs == after, "Preview or refusal touched output files")
        else:
            require(png.name not in outputs and png.name in after and
                    {name: value for name, value in after.items() if name != png.name} == outputs,
                    "Expected just one new PNG")
            workspace.owned(png)
            require(fixture.entry_stat(png).st_nlink == 1, "Published PNG has unexpected aliases")
            workspace.files[png] = fixture.identity(png, False)
        fields = {"status", "reason", "expected", "output", "width", "height", "alpha",
                  "source_bytes", "output_bytes", "sha256"}
        if run is not None:
            fields.add("reference")
        require(set(result) == fields, "Unexpected Batch receipt fields")
        if refusal:
            require(result["status"] == "failed" and refusal in result["reason"]
                    and result.get("reference", "") == ""
                    and not any(v for k, v in result.items() if k not in ("reason", "status")),
                    f"Wrong refusal for {path.name}")
            checks.setdefault("refusals", []).append([path.name, refusal])
            return
        require(Path(result["output"]) == png and result["source_bytes"] == path.stat().st_size
                and re.fullmatch("[0-9a-f]{64}", result["expected"]), "Invalid Batch receipt")
        if action == "preview":
            require(result["status"] == "ready" and result["output_bytes"] == 0
                    and result["sha256"] == "", "Bad preview")
        else:
            require(result["status"] == "verified" and result["expected"] == token
                    and result["sha256"] == fixture.sha256(png)
                    and result["output_bytes"] == png.stat().st_size, "Published output mismatch")
        return result, costs

    def complete(path, mode, pixels, width=256, height=128):
        preview, pcost = request(path, mode=mode)
        result, ccost = request(path, "convert", preview["expected"], mode)
        channels = len(pixels) // (width * height)
        for reply in (preview, result):
            require((reply["width"], reply["height"], reply["alpha"]) ==
                    (width, height, channels == 4), "Wrong dimensions or transparency")
        png = Path(result["output"])
        start = perf_counter()
        actual = read_png(png.read_bytes(), width, height, channels)
        require(actual == pixels, "Decoded pixels differ from the independent reference")
        witness_ms = (perf_counter() - start) * 1000
        last[path.name + "/" + mode] = dict(width=width, height=height, channels=channels,
                                            pixel_sha256=hashlib.sha256(actual).hexdigest(),
                                            png_bytes=result["output_bytes"], png_sha256=result["sha256"],
                                            webp_bytes=result["source_bytes"], webp_sha256=fixture.sha256(path))
        workspace.delete(png)
        return {"preview": pcost, "convert": ccost, "independent_readback_ms": witness_ms}

    qualify_shelf(workspace, exe, request)
    if shelf_only:
        return
    patterned = source / "Résumé 透明.WebP"
    workspace.write(patterned, RGBA)
    rgba = stripes(4)
    for mode in ("fast", "small", "balanced"):
        complete(patterned, mode, rgba)
    runs = workspace.report["timed_pairs"] = []
    for _ in range(21):
        runs.append(complete(patterned, "balanced", rgba))
    for phase in ("preview", "convert"):
        checks[phase] = {key: fixture.percentile([sample[phase][key] for sample in runs])
                         for key in runs[0][phase] if all(sample[phase].get(key) is not None for sample in runs)}
    checks["independent_readback_ms"] = fixture.percentile([row["independent_readback_ms"] for row in runs])
    checks["convert_images_per_second"] = round(len(runs) * 1000 / sum(
        item["convert"]["process_ms"] for item in runs), 3)
    checks["verified"] = last
    pattern = dict(pattern="book-{n}-{name}-{width}x{height}", position=4)
    planned = "book-04-Résumé 透明-256x128.png"
    preview, costs = request(patterned, naming=pattern, filename=planned)
    # Neither a modified order nor a literal recipe emitting the very
    # same name can reuse an approval from the original template.
    for changed in (dict(pattern, position=5), dict(pattern=planned[:-4], position=4)):
        request(patterned, "convert", preview["expected"], naming=changed, refusal="preview no longer matches")
    for changed in ("../moved", r"..\moved", r"D:\moved", "LPT1", "x:stream", ".", "file."):
        request(patterned, naming=dict(pattern=changed, position=1), refusal="Windows filename")
    for changed in ("", "X.png", "{pos}", "{N}", "x{", "{name}}", " {n}", "x" * 129):
        request(patterned, naming=dict(pattern=changed, position=1), refusal="Use plain text")
    for changed in (dict(pattern, position=0), dict(pattern, position=17)):
        request(patterned, naming=changed, refusal="Use plain text")
    for malformed in (None, {}, "name", dict(pattern, suffix="X"), dict(pattern, position=True)):
        request(patterned, naming=malformed, refusal="Expected one bounded")
    approved, conversion = request(patterned, "convert", preview["expected"], naming=pattern, filename=planned)
    output = dest / planned
    pixels = read_png(output.read_bytes(), 256, 128, 4)
    require(pixels == rgba and approved["sha256"] == fixture.sha256(output), "Named PNG mismatch")
    request(patterned, naming=pattern, refusal="PNG already exists")
    workspace.delete(output)
    checks["naming"] = dict(preview=costs, conversion=conversion, pixel_sha256=hashlib.sha256(pixels).hexdigest(),
                             approved=True, duplicate_refused=True, recipe_bound=True)
    workspace.persist()
    opaque, gray = source / "opaque.webp", source / "flat.webp"
    workspace.write(opaque, RGB)
    complete(opaque, "balanced", stripes(3))
    workspace.write(gray, GRAY)
    complete(gray, "balanced", b"\x7f" * (32 * 32 * 3), 32, 32)
    hidden = source / "alpha-hint-clear.webp"
    workspace.write(hidden, RGBA[:24] + b"\0" + RGBA[25:])
    complete(hidden, "balanced", rgba)

    for name, payload, reason in (
        ("animated.webp", ANIMATION, "Animated"), ("truncated.webp", RGB[:-1], "complete static"),
        ("too-wide.webp", RGB[:21] + struct.pack("<I", 8192) + RGB[25:], "complete static"),
        ("video.webp", b"\x1a\x45\xdf\xa3", "complete static"),
        ("wrong.jpg", RGB, "complete static"),
    ):
        workspace.write(source / name, payload)
        request(source / name, refusal=reason)
    for flag, name in [(32, "ICCP"), (8, "EXIF"), (4, "XMP ")]:
        header = b"VP8X" + struct.pack("<II", 10, flag) + b"\xff\0\0\x7f\0\0"
        tag = name.encode() + struct.pack("<I", 4) + b"test"
        body = b"WEBP" + header + (tag + RGB[12:] if flag == 32 else RGB[12:] + tag)
        path = source / (name.strip() + ".webp")
        workspace.write(path, b"RIFF" + struct.pack("<I", len(body)) + body)
        request(path, refusal="Animated")

    token = request(opaque)[0]["expected"]
    request(opaque, "convert", token, "small", refusal="preview no longer matches")
    workspace.move(opaque, source / "previous.webp")
    workspace.write(opaque, RGB)
    request(opaque, "convert", token, refusal="preview no longer matches")
    workspace.hardlink(opaque, source / "alias.webp")
    request(opaque, refusal="Links and placeholders")
    token = request(patterned)[0]["expected"]
    existing = dest / patterned.with_suffix(".png").name
    workspace.write(existing, b"Do not overwrite this unrelated output")
    request(patterned, "convert", token, refusal="already exists")
    request(patterned, refusal="already exists")

    large = source / "cancel.webp"
    workspace.write(large, LARGE)
    preview, _ = request(large)
    require(preview["width"] == preview["height"] == 2048, "Large input preview failed")
    request(large, "convert", preview["expected"], refusal="Cancelled", cancel=True)
    require(not any(workspace.profile.iterdir()), "Unexpected profile write")
    checks["preservation"] = "Source identities, attributes, lengths, links, timestamps and SHA-256 verified"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--shelf-only", action="store_true", help="Skip the full Batch regression suite")
    args = parser.parse_args()
    exe = args.exe.resolve(strict=True)
    require(os.name == "nt" and exe.name.lower() == "reflexcore.exe", "Supply the Windows runtime")
    workspace = fixture.Workspace()
    print(f"Owned test root: {workspace.root}\nQualification receipt: {workspace.report_path}", flush=True)
    try:
        workspace.report.update(
            schema="reflexcore.batch.qualification.v1", binary_sha256=fixture.sha256(exe),
            harness_sha256=fixture.sha256(Path(__file__).resolve()),
            method="Fresh CLI for each request. 21 Shelf checks after warmup on a single 256x128 RGBA PNG. "
                   "Process launch to exit includes native checks. OS transfer counters include pipes and "
                   "cached I/O. CPU resolution is OS-dependent.",
            batch="Shelf only" if args.shelf_only else "21 balanced 256x128 VP8L RGBA pairs after warmup. "
                                                     "Independent readback timed separately.")
        qualify(workspace, exe, args.shelf_only)
        workspace.report["status"] = "passed"
    except BaseException as error:
        workspace.report.update(status="failed", failure=str(error))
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
