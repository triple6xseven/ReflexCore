"""Independent, read-only qualification of both native semantic preview routes.

Run against a locked Windows release executable, once per exact source revision:
    python -B tasks/Test-AshleyWorldSemantic.py target/release/reflexcore.exe

Only generated requests are sent. No selected folder, model, UI, queue job or
effect is exercised. A failed expectation is reported as such, not as success.
The expected bindings are frozen from the documented v1 contract, not derived
from the candidate's registry or replies.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading


MODES = {
    "--preview-selection": "reflexcore.selection.preview.v1",
    "--preview-inspection": "reflexcore.folder.preview.v1",
}
BINDINGS = {
    "L": ("folder.find_largest", "find_largest", "pinned_file_size_maximum_v1"),
    "E": ("folder.find_empty", "find_empty", "pinned_file_length_v1"),
    "D": ("folder.find_duplicate_content", "find_duplicate_content", "bounded_pinned_byte_equality_v1"),
    "S": ("shelf.preview_webp_png", "preview_shelf_png", "shelf_webp_png_destination_v1"),
}
# L/E/D apply to both routes; S only to selection; U is a valid but
# unsupported brief. These are deliberately independent of the existing
# three direct inspection fixtures and the normalizer's reference algorithm.
PHRASES = (
    ("L", "  LIST   THE BIGGEST FILES IN THIS FOLDER!  "),
    ("L", "WHICH FILES ARE THE LARGEST?"),
    ("L", "Перечисли самые крупные файлы тут."),
    ("L", "Покажи самый тяжёлый файл!"),
    ("E", "Show zero byte files here"),
    ("E", "Выведи файлы размером 0 байт в этой папке."),
    ("E", "найди\u00a0файлы\u2003нулевого\u3000размера"),
    ("D", "Group the files with identical contents here"),
    ("D", "Сгруппируй файлы с одинаковым содержимым в этой папке"),
    ("D", "Перечисли одинаковые файлы тут."),
    ("S", "Show the PNG preview for the selected Shelf WebP"),
    ("S", "Предпросмотр выбранного WebP из Shelf в PNG?"),
    ("S", "prepare a PNG from WebP."),
    ("U", "Find the smallest file"),
    ("U", "Покажи самые маленькие файлы"),
    ("U", "List files with identical names here"),
    ("U", "List exact duplicates recursively"),
    ("U", "Выведи пустые каталоги тут"),
    ("U", "Preview the selected PNG as WebP"),
    ("U", "Конвертируй выбранный JPG в PNG"),
    ("U", "Prepare a PNG from the selected Shelf WebP and delete the source"),
    ("U", "Do not list the biggest files"),
    ("U", "Не выводи файлы нулевого размера"),
    ("U", "List empty files or exact duplicates"),
    ("U", "Найди самые большие файлы либо дубликаты"),
    ("U", "List the biggest files; list empty files"),
    ("U", "Покажи дубликаты, затем выведи пустые файлы."),
    ("U", "List the biggest files other than sample.txt"),
    ("U", "Перечисли пустые файлы кроме alpha.txt."),
    ("U", "Find identical files /tmp/fixture"),
    ("U", "Преобразуй выбранный WebP из Shelf в PNG с перезаписью"),
    ("U", 'Show the "empty files"'),
    ("U", "List largest files --recursive"),
    ("U", "List empty files!!"),
    ("U", "List empty files ."),
    ("U", "List\tempty files"),
    ("U", "List\u0085empty files"),
    ("U", "List empty files\u007f"),
    ("U", "List empty\u0000 files"),
    ("U", "List\u200b empty files"),
    ("U", "Покажи самый тяже\u0308лый файл"),
    ("U", "Покажи пустыe файлы"),
    ("U", "LİST zero byte files"),
    ("U", ""),
)


def require(condition, reason):
    if not condition:
        raise AssertionError(reason)


def wire(brief):
    return json.dumps({"brief": brief}, ensure_ascii=False).encode("utf-8") + b"\n"


def cases():
    for index, (kind, phrase) in enumerate(PHRASES, 1):
        yield f"phrase-{index:02}", wire(phrase), kind, False, False
    for language, phrase in (
        ("en", "List biggest files."),
        ("ru", "Покажи самый тяжелый файл"),
    ):
        for size in (767, 768, 769):
            pad = size - len(phrase.encode("utf-8"))
            prefix = " " * pad if language == "en" else "\u00a0" * (pad // 2) + " " * (pad % 2)
            brief = prefix + phrase
            require(len(brief.encode("utf-8")) == size, "bad corpus byte count")
            yield f"brief-{language}-{size}", wire(brief), "L" if size <= 768 else "U", False, False
    raw = b'{"brief":"List biggest files."}'
    for size in (16383, 16384, 16385):
        packet = raw + b" " * (size - len(raw) - 1) + b"\n"
        require(len(packet) == size, "bad wire byte count")
        yield f"wire-{size}", packet, "L" if size <= 16384 else None, False, False
    yield "wire-leading-space", b" \t\r" + raw + b"\n", "L", False, False
    yield "wire-bom", b"\xef\xbb\xbf" + raw + b"\n", "L", False, False
    yield "wire-bom-leading-space", b"\xef\xbb\xbf \t\r" + raw + b"\n", "L", False, False
    yield "wire-no-newline", raw, None, True, False
    for name, packet in (
        ("duplicate-brief", b'{"brief":"List biggest files.","brief":"Do not list the biggest files"}\n'),
        ("wrong-brief-type", b'{"brief":42}\n'),
        ("extra-permission", b'{"brief":"List biggest files.","permission":"all"}\n'),
        ("missing-brief", b'{}\n'),
        ("malformed-json", b'{"brief":\n'),
        # A positional array is valid JSON but contains no named brief field.
        # Both preview protocols document one named field, not a tuple.
        ("positional-array", b'["List biggest files."]\n'),
        ("positional-array-unsupported", b'["List smallest files."]\n'),
        ("top-level-string", b'"List biggest files."\n'),
        ("empty-array", b'[]\n'),
    ):
        yield name, packet, None, False, False
    yield "queue-context", raw + b"\n", None, False, True


def expected(kind, mode):
    if kind is None:
        return None
    data = {"schema": MODES[mode], "status": "unsupported"}
    if kind == "U" or (kind == "S" and mode == "--preview-inspection"):
        return data
    skill, tool, verifier = BINDINGS[kind]
    data.update(status="selection_required", skill=skill, tool=tool, version=1, verifier=verifier)
    return data


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, f"duplicate reply field {key!r}")
        result[key] = value
    return result


def observe(exe, mode, packet, close_input, queue_context, root):
    env = dict(os.environ, LOCALAPPDATA=str(root), APPDATA=str(root), TEMP=str(root),
               TMP=str(root), REFLEXCORE_FILE_INTELLIGENCE_DISABLED="1")
    env.pop("REFLEXCORE_QUEUE_MANIFEST", None)
    if queue_context:
        # Only presence of this variable matters; no real manifest is provided.
        env["REFLEXCORE_QUEUE_MANIFEST"] = "ashley-generated-nonexistent"
    with subprocess.Popen([str(exe), "handoff", mode], cwd=root, env=env,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as proc:
        errors = []

        def send():
            try:
                # The queue-context guard must refuse before reading a
                # request. Leave the input pipe open and send no bytes.
                if not queue_context:
                    proc.stdin.write(packet)
                    proc.stdin.flush()
                if close_input:
                    proc.stdin.close()
            except OSError as error:
                errors.append(error)

        feeder = threading.Thread(target=send, daemon=True)
        feeder.start()
        try:
            # Include feed time in the deadline: an oversized request
            # must not block this qualification before wait() starts.
            proc.wait(timeout=12)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=5)
            feeder.join(timeout=3)
        require(not feeder.is_alive(), "request writer did not terminate")
        if errors:
            raise errors[0]
        out, err = proc.stdout.read(), proc.stderr.read()
        return proc.returncode, out, err


def verify(result, wanted):
    code, out, err = result
    if wanted is None:
        require(code != 0 and not out, f"malformed request accepted: exit={code}, stdout={out[:256]!r}")
        return
    require(code == 0 and not err and len(out) < 4096,
            f"unexpected worker outcome: exit={code}, stdout={out[:256]!r}, stderr={err[:256]!r}")
    actual = json.loads(out.decode("utf-8"), object_pairs_hook=unique_object)
    require(type(actual) is dict, "reply is not a JSON object")
    require(actual == wanted, f"expected {wanted!r}, got {actual!r}")
    if "version" in wanted:
        require(type(actual["version"]) is int, "binding version must be integer, not bool/float")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    exe = parser.parse_args().executable.resolve(strict=True)
    require(exe.is_file(), "executable must be a file")
    failures = []
    summary = {mode: {"pass": 0, "fail": 0, "proposed": 0, "unsupported": 0,
                      "malformed_refused": 0} for mode in MODES}
    with tempfile.TemporaryDirectory(prefix="ashley-semantic-") as directory:
        root = Path(directory)
        for mode, counts in summary.items():
            for name, packet, kind, close_input, queue_context in cases():
                wanted = expected(kind, mode)
                try:
                    verify(observe(exe, mode, packet, close_input, queue_context, root), wanted)
                    counts["pass"] += 1
                    category = ("malformed_refused" if wanted is None else
                                "proposed" if wanted["status"] == "selection_required" else "unsupported")
                    counts[category] += 1
                except (AssertionError, ValueError, OSError, subprocess.SubprocessError) as error:
                    counts["fail"] += 1
                    failures.append(f"{mode}/{name}: {error}")
        require(not list(root.iterdir()), "preview created files in the isolated root")
    print(json.dumps({"routes": summary, "failures": failures}, ensure_ascii=False, indent=2))
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
