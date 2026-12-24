"""Compile the exact pure CodexUsage regions, change check and Pair kernel.

No screen access, window, account, model, input action, OCR engine or real data.
"""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest


class CodexUsagePairTest(unittest.TestCase):
    def test_exact_csharp_pair_bytes_and_regions(self):
        dotnet = shutil.which("dotnet")
        if dotnet is None:
            self.skipTest("requires installed .NET 8 SDK")
        root = Path(__file__).resolve().parents[1]
        source = (root / "ui/CodexUsage.cs").read_text(encoding="utf-8")
        dimensions = source[source.index("    internal const int Width"):
                            source.index("    static readonly Regex Duration")]
        core = source[source.index("    // The change check"):
                      source.index("\n    static int Middle")]
        fixture = root / "tests/CodexUsagePairFixture.cs"
        with tempfile.TemporaryDirectory(prefix="reflex-codex-pair-") as temp:
            scratch = Path(temp)
            pure = scratch / "Exact.cs"
            pure.write_text("using System;\nnamespace Study;\ninternal static class CodexUsagePairCore {\n"
                            + dimensions + core + "\n}\n", encoding="utf-8")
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
            refs = max(installed, key=lambda p: tuple(map(int, p.name.split(".")))) / "ref/net8.0"
            binary = scratch / "Fixture.dll"
            response = scratch / "compile.rsp"
            args = ["/nologo", "/target:exe", "/langversion:10", "/optimize+", "/deterministic+", "/nostdlib+",
                    f'/out:"{binary}"']
            args.extend(f'/reference:"{dll}"' for dll in sorted(refs.glob("*.dll")))
            args.extend(f'"{p}"' for p in [pure, fixture])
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
            self.assertRegex(run.stdout, r"PASS Codex usage pair: [1-9]\d+ checks; synthetic pixels only")
            print(run.stdout.strip())


if __name__ == "__main__":
    unittest.main(verbosity=2)
