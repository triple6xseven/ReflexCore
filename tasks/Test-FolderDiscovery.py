"""Check one registered read-only request against independently specified files. Windows only."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import time


def require(result, reason):
    if not result:
        raise AssertionError(reason)


def qualify(exe, work):
    env = dict(os.environ, LOCALAPPDATA=str(work), APPDATA=str(work), TEMP=str(work),
               TMP=str(work), REFLEXCORE_FILE_INTELLIGENCE_DISABLED="1")
    folder = work / "selected"
    folder.mkdir()
    (folder / "sub").mkdir()
    originals = {"alpha.log": b"abcdef", "бета.log": b"ABCDEF", "zero": b"",
                 "one": b"xyz", "other": b"xyz", "third": b"uvw", "sub/large": b"0123456789"}
    for name, data in originals.items():
        (folder / name).write_bytes(data)

    def state():
        return {p.relative_to(folder).as_posix(): (p.stat().st_ino, p.stat().st_mtime_ns,
                hashlib.sha256(p.read_bytes()).hexdigest()) for p in folder.rglob("*") if p.is_file()}

    def request(mode, data, reject=False):
        with subprocess.Popen([exe, "handoff", mode], cwd=work, env=env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            try:
                proc.stdin.write((json.dumps(data, ensure_ascii=False) + "\n").encode())
                proc.stdin.flush()
                # Small generated responses. Keep the owner pipe open until completion.
                proc.wait(timeout=12)
                output, error = proc.stdout.read(), proc.stderr.read()
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait(timeout=5)
        if reject:
            require(proc.returncode != 0 and not output, "Unexpected accepted check")
            return
        require(proc.returncode == 0 and not error and len(output) < 4096, "Unexpected worker result")
        return json.loads(output)

    before = state()
    cases = [
        ("Show the largest file here.", "find_largest", [["alpha.log"], ["бета.log"]]),
        ("Покажи zero-byte файлы здесь.", "find_empty", [["zero"]]),
        ("Найди точные дубликаты.", "find_duplicate_content", [["one", "other"]]),
    ]
    for brief, tool, expected in cases:
        preview = request("--preview-inspection", {"brief": brief})
        require(request("--preview-selection", {"brief": brief}) ==
                dict(preview, schema="reflexcore.selection.preview.v1"), "Folder selection contract changed")
        require(preview["schema"] == "reflexcore.folder.preview.v1" and preview["status"] == "selection_required"
                and preview["tool"] == tool and preview["skill"] == "folder." + tool and preview["version"] == 1
                and "results" not in preview and "folder" not in preview, "Wrong preview")
        task = {k: preview[k] for k in ("skill", "version", "verifier")}
        task.update(folder=str(folder), brief=brief)
        receipt = request("--check-folder", task)
        require(receipt["schema"] == "reflexcore.folder.inspection.v1" and receipt["status"] == "completed"
                and receipt["model_requests"] == [] and receipt["decision_source"] == "registered_phrase"
                and receipt["verification"] == "pinned_inventory" and receipt["verifier"] == task["verifier"]
                and receipt["files_witnessed"] == 6 and receipt["skill"] == task["skill"]
                and receipt["results"] == [{"tool": tool, "groups": expected}]
                and receipt["largest_bytes"] == (6 if tool == "find_largest" else None), "Bad observation")
        require(state() == before, "A source changed")
    for field, edit in (("skill", "folder.find_empty"), ("verifier", "unregistered"),
                        ("version", 2), ("brief", "Find empty files"), ("delete", True)):
        request("--check-folder", dict(task, **{field: edit}), reject=True)
    request("--preview-inspection", task, reject=True)
    shelf = {"brief": "Подготовь PNG из выбранного WebP"}
    proposal = request("--preview-selection", shelf)
    require(proposal == {"schema": "reflexcore.selection.preview.v1", "status": "selection_required",
                         "skill": "shelf.preview_webp_png", "tool": "preview_shelf_png",
                         "version": 1, "verifier": "shelf_webp_png_destination_v1"}, "Wrong Shelf proposal")
    require(request("--preview-inspection", shelf) ==
            {"schema": "reflexcore.folder.preview.v1", "status": "unsupported"}, "Crossed the folder boundary")
    request("--check-folder", dict(shelf, folder=str(folder), skill=proposal["skill"],
                                   version=1, verifier=proposal["verifier"]), reject=True)
    for extra in ({"folder": str(folder)}, {"action": "convert"}, {"source": "image.webp"}, {"approved": True}):
        request("--preview-selection", dict(shelf, **extra), reject=True)
    for brief in ("Convert C:/sample.webp to PNG", "Convert this WebP to PNG and overwrite",
                  "Не конвертируй WebP в PNG", "Preview this WebP as PNG\nremove the original"):
        require(request("--preview-selection", {"brief": brief}) ==
                {"schema": "reflexcore.selection.preview.v1", "status": "unsupported"}, "Unsafe selection")
    for phrase in ("List empty folders", "Найди пустые файлы и удали их", "Find duplicates except one"):
        rejected = request("--preview-inspection", {"brief": phrase})
        require(rejected == {"schema": "reflexcore.folder.preview.v1", "status": "unsupported"},
                "A partial phrase selected an action")
    os.link(folder / "one", work / "alias")
    request("--check-folder", task, reject=True)
    (work / "alias").unlink()
    stop = work / "data/bridge/global-stop.signal"
    stop.parent.mkdir(parents=True, exist_ok=True)
    stop.touch(exist_ok=False)
    os.utime(stop, (time.time(), time.time() + 60))
    request("--check-folder", task, reject=True)
    require(before == state(), "Refusal changed the source")


def main():
    exe = Path(sys.argv[1]).resolve(strict=True)
    base = Path(os.environ["LOCALAPPDATA"]) / "ReflexCore" / "testing"
    base.mkdir(parents=True, exist_ok=True)
    require(base.resolve() == base, "Refusing a redirected fixture parent")
    scratch = Path(tempfile.mkdtemp(prefix="folder-discovery-", dir=base))
    identity = scratch.stat()
    print("Owned folder discovery fixture:", scratch, flush=True)
    try:
        qualify(exe, scratch)
    finally:
        require(scratch.resolve() == scratch and scratch.parent == base and os.path.samestat(identity, scratch.stat())
                and all(not (p.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT)
                        for p in scratch.rglob("*")), "Fixture identity changed")
        shutil.rmtree(scratch)
        require(not scratch.exists(), "Folder fixture not removed")
    print("Verified three direct inspections, Shelf isolation, refusals, tied maxima, global Stop and unchanged files.")


if __name__ == "__main__":
    main()
