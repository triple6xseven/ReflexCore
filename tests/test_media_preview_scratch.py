"""Compile the exact Media Hunter cache trim and clear methods with stubs.

No WPF, screen, real files, network, installed model, or NuGet restore.
"""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest


class MediaPreviewScratchTest(unittest.TestCase):
    def test_exact_cache_membership_and_scratch_lifetime(self):
        dotnet = shutil.which("dotnet")
        if dotnet is None:
            self.skipTest("requires an installed .NET 8 SDK")
        root = Path(__file__).resolve().parents[1]
        source = (root / "ui/BrowserMediaWidgetPreview.cs").read_text(encoding="utf-8")
        # Slice the exact single-file methods; stubs stand in for WPF references.
        key = source[source.index("        static (string, string, int, int, int) PreviewKey"):
                     source.index("\n        void InstallThumbnailColumn")]
        clear = source[source.index("        void ClearThumbnails()"):
                       source.index("        // Pure scratch")].replace(
                           "void ClearThumbnails()", "public void ClearThumbnails()", 1)
        trim = source[source.index("        // Pure scratch"):
                      source.index("\n        bool OnScreen")].replace(
                          "void TrimThumbnails(", "public void TrimThumbnails(", 1)
        wrapper = """
using System;
using System.Collections.Generic;
using System.Threading;
using Key = System.ValueTuple<string,string,int,int,int>;
public sealed class MediaQueueJob {
    public string Id, Name, Status;
    public int Bytes, Width, Height;
}
namespace Study {
    public sealed class FakeRow { public bool Cleared; public void SetPreview(object value) { Cleared = value == null; } }
    public sealed class FakeTimer { public bool Stopped; public void Stop() { Stopped = true; } }
    public sealed class Cache {
        public readonly Dictionary<Key, object> pictures = new();
        public readonly List<FakeRow> rows = new();
        public readonly FakeTimer pendingPreviews = new();
        public CancellationTokenSource previewWork;
        public bool previewDirty;
        public bool HasScratch => validPreviewKeys != null || stalePreviewKeys != null;
        public int ValidCount => validPreviewKeys?.Count ?? 0;
        public int StaleCount => stalePreviewKeys?.Count ?? 0;
        public int ValidCapacity => validPreviewKeys?.EnsureCapacity(0) ?? 0;
        public int StaleCapacity => stalePreviewKeys?.Capacity ?? 0;
"""
        with tempfile.TemporaryDirectory(prefix="reflex-preview-scratch-") as temp:
            scratch = Path(temp)
            exact = scratch / "Exact.cs"
            exact.write_text(wrapper + key + clear + trim + "\n    }\n}\n", encoding="utf-8")
            fixture = root / "tests/MediaPreviewScratchFixture.cs"
            env = dict(os.environ, DOTNET_CLI_HOME=str(scratch / "dotnet-home"),
                       DOTNET_SKIP_FIRST_TIME_EXPERIENCE="1", DOTNET_NOLOGO="1",
                       DOTNET_CLI_TELEMETRY_OPTOUT="1", NUGET_PACKAGES=str(scratch / "packages"),
                       DOTNET_CLI_WORKLOAD_UPDATE_NOTIFY_DISABLE="true")
            sdks = subprocess.run([dotnet, "--list-sdks"], cwd=scratch, env=env,
                                  capture_output=True, text=True, timeout=30, check=True).stdout
            versions = re.findall(r"^(8\.0\.\d+)\s+\[([^\r\n]+)\]", sdks, re.MULTILINE)
            if not versions:
                self.skipTest("requires local .NET 8 SDK")
            version, sdk_dir = max(versions, key=lambda x: tuple(map(int, x[0].split("."))))
            sdk_dir = Path(sdk_dir)
            compiler = sdk_dir / version / "Roslyn/bincore/csc.dll"
            packs = sdk_dir.parent / "packs/Microsoft.NETCore.App.Ref"
            installed = [p for p in packs.glob("8.0.*") if re.fullmatch(r"8\.0\.\d+", p.name) and (p / "ref/net8.0").is_dir()]
            if not compiler.is_file() or not installed:
                self.skipTest("requires local .NET 8 compiler/reference pack")
            reference = max(installed, key=lambda p: tuple(map(int, p.name.split(".")))) / "ref/net8.0"
            binary = scratch / "Fixture.dll"
            response = scratch / "compile.rsp"
            args = ["/nologo", "/target:exe", "/langversion:9", "/optimize+", "/deterministic+", "/nostdlib+",
                    f'/out:"{binary}"']
            args.extend(f'/reference:"{dll}"' for dll in sorted(reference.glob("*.dll")))
            args.extend(f'"{p}"' for p in [exact, fixture])
            response.write_text("\n".join(args) + "\n", encoding="utf-8")
            build = subprocess.run([dotnet, str(compiler), "@" + str(response)], cwd=scratch, env=env,
                                   capture_output=True, text=True, timeout=120)
            self.assertEqual(build.returncode, 0, build.stdout + build.stderr)
            binary.with_suffix(".runtimeconfig.json").write_text(json.dumps({"runtimeOptions": {
                "tfm": "net8.0", "framework": {"name": "Microsoft.NETCore.App", "version": "8.0.0"},
                "rollForward": "LatestPatch"}}), encoding="utf-8")
            run = subprocess.run([dotnet, str(binary)], cwd=scratch, env=env,
                                 capture_output=True, text=True, timeout=30)
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
            self.assertRegex(run.stdout, r"PASS Media preview scratch: [1-9]\d+ checks; synthetic cache only")
            print(run.stdout.strip())


if __name__ == "__main__":
    unittest.main(verbosity=2)
