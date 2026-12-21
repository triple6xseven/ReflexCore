"""Offline checks for the Studio font maintenance entry point."""
import builtins
import contextlib
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import runpy
import sys
import tempfile
import types
import unittest
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "tools" / "Import-StudioFontCollection.py"


def load_importer():
    spec = importlib.util.spec_from_file_location("studio_font_importer", SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def optional_fonttools(font_factory):
    modules = {
        name: types.ModuleType(name)
        for name in ("fontTools", "fontTools.ttLib", "fontTools.varLib", "fontTools.varLib.instancer")
    }
    modules["fontTools.ttLib"].TTFont = font_factory

    def unexpected_instancing(*args, **kwargs):
        raise AssertionError("Static fixture must not call the variable-font instancer")

    modules["fontTools.varLib.instancer"].instantiateVariableFont = unexpected_instancing
    return patch.dict(sys.modules, modules)


@contextlib.contextmanager
def no_fonttools_or_side_effects():
    original_import = builtins.__import__

    def guarded_import(name, *args, **kwargs):
        if name.split(".")[0] == "fontTools":
            raise AssertionError("fontTools imported outside an explicit refresh")
        return original_import(name, *args, **kwargs)

    def unexpected(*args, **kwargs):
        raise AssertionError("Unexpected network, file write or worker launch")

    with patch("builtins.__import__", side_effect=guarded_import), \
         patch("urllib.request.urlopen", side_effect=unexpected), \
         patch.object(Path, "mkdir", side_effect=unexpected), \
         patch.object(Path, "write_text", side_effect=unexpected), \
         patch.object(Path, "write_bytes", side_effect=unexpected), \
         patch("concurrent.futures.ThreadPoolExecutor", side_effect=unexpected):
        yield


class ImportStudioFontsTest(unittest.TestCase):
    def test_import_needs_no_fonttools_network_or_output(self):
        with no_fonttools_or_side_effects():
            self.assertTrue(callable(load_importer().main))

    def test_cli_help_needs_no_fonttools_or_output(self):
        output = io.StringIO()
        with no_fonttools_or_side_effects(), contextlib.redirect_stdout(output):
            with patch.object(sys, "argv", [str(SCRIPT), "--help"]):
                with self.assertRaisesRegex(SystemExit, "^0$"):
                    runpy.run_path(str(SCRIPT), run_name="__main__")
        self.assertIn("--output-dir", output.getvalue())

    def test_default_paths_and_catalog_order_are_preserved(self):
        module = load_importer()
        lookup = {}
        original_cwd = Path.cwd()
        with tempfile.TemporaryDirectory() as directory:
            os.chdir(directory)
            try:
                def fake_build(job, *, font_paths, base, **_):
                    self.assertIs(font_paths, lookup)
                    self.assertEqual(base, Path("ui/Fonts"))
                    self.assertTrue((base / "Licenses").is_dir())
                    category, name = job
                    return {"category": category, "name": name}

                with optional_fonttools(object), patch.object(module, "discover_font_paths", return_value=lookup):
                    with patch.object(module, "build", side_effect=fake_build):
                        module.main([])
                catalog = json.loads(Path("ui/Fonts/catalog.json").read_text(encoding="utf-8"))
            finally:
                os.chdir(original_cwd)
        self.assertEqual(len(catalog), 51)
        self.assertEqual(len({record["name"] for record in catalog}), 51)
        shipped = json.loads((ROOT / "ui/Fonts/catalog.json").read_text(encoding="utf-8"))
        self.assertEqual(
            [(row["category"], row["name"]) for row in catalog],
            [(row["category"], row["name"]) for row in shipped],
        )

    def test_explicit_refresh_fetches_only_fixture_and_writes_original_face(self):
        module = load_importer()
        fixture = (ROOT / "ui/Fonts/firamono.ttf").read_bytes()
        notice = (ROOT / "ui/Fonts/Licenses/firamono.txt").read_bytes()
        expected = next(row for row in json.loads(
            (ROOT / "ui/Fonts/catalog.json").read_text(encoding="utf-8")
        ) if row["name"] == "Fira Mono")
        api = "https://api.github.com/repos/google/fonts/git/trees/"
        blobs = {
            api + module.revision: json.dumps({"tree": [{"path": "ofl", "sha": "fixture"}]}).encode(),
            api + "fixture?recursive=1": json.dumps({"tree": [
                {"type": "blob", "path": expected["source_entry"].split("/", 1)[1]},
                {"type": "blob", "path": "firamono/OFL.txt"},
            ]}).encode(),
            expected["source"]: fixture,
            expected["notice"]: notice,
        }
        seen = []

        def fake_get(url):
            seen.append(url)
            return blobs[url]

        class StaticFace:
            def __init__(self, stream, *, recalcTimestamp):
                self.name = types.SimpleNamespace(getDebugName=lambda field: "Fira Mono")
                if stream.read() != fixture or recalcTimestamp:
                    raise AssertionError("Unexpected input to font parser")

            def __contains__(self, key):
                return False

            def __getitem__(self, key):
                if key != "name":
                    raise KeyError(key)
                return self.name

            def getBestCmap(self):
                return {ord(c): c for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"}

        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory) / "staged"
            with optional_fonttools(StaticFace), patch.object(module, "sets", {"Terminal": "Fira Mono"}):
                with patch.object(module, "get", side_effect=fake_get), contextlib.redirect_stdout(io.StringIO()):
                    module.main(["--output-dir", str(out)])
            self.assertEqual((out / "firamono.ttf").read_bytes(), fixture)
            self.assertEqual((out / "Licenses/firamono.txt").read_bytes(), notice)
            [row] = json.loads((out / "catalog.json").read_text(encoding="utf-8"))
            digest = hashlib.sha256(fixture).hexdigest()
            self.assertEqual(row["source_sha256"], digest)
            self.assertEqual(row["bundled_sha256"], digest)
            self.assertEqual(row["source"], expected["source"])
            self.assertEqual(row["notice"], expected["notice"])
            self.assertEqual(row["family"], "Fira Mono")
            self.assertEqual(row["static_axes"], {})
        self.assertEqual(seen, list(blobs))

    def test_worker_failure_does_not_replace_catalog(self):
        module = load_importer()
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory)
            catalog = out / "catalog.json"
            catalog.write_bytes(b"previous catalog\n")
            with optional_fonttools(object), patch.object(module, "sets", {"Terminal": "Fira Mono"}):
                with patch.object(module, "discover_font_paths", return_value={}):
                    with patch.object(module, "build", side_effect=RuntimeError("fixture failure")):
                        with self.assertRaisesRegex(RuntimeError, "^fixture failure$"):
                            module.main(["--output-dir", str(out)])
            self.assertEqual(catalog.read_bytes(), b"previous catalog\n")


if __name__ == "__main__":
    unittest.main()
