"""Compile the exact pure Oracle grant core and production frame definitions.

No Windows calls, capture, input, MCP, user profile, or NuGet downloads.
Tests are discoverable by the existing offline Python CI command.
"""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest


class OracleObservationGrantTest(unittest.TestCase):
    def test_exact_csharp_contract(self):
        dotnet = shutil.which("dotnet")
        if dotnet is None:
            self.skipTest("requires an installed .NET 8 SDK")
        root = Path(__file__).resolve().parents[1]
        sources = [root / "ui/OracleObservationGrant.cs",
                   root / "tools/ReflexVision-WindowSession.cs",
                   root / "tools/ReflexCore-OracleObservationProtocol.cs",
                   root / "tests/OracleObservationGrantFixture.cs"]
        with tempfile.TemporaryDirectory(prefix="reflex-oracle-grant-") as temp:
            scratch = Path(temp)
            env = dict(os.environ, DOTNET_CLI_HOME=str(scratch / "dotnet-home"),
                       DOTNET_SKIP_FIRST_TIME_EXPERIENCE="1", DOTNET_NOLOGO="1",
                       DOTNET_CLI_TELEMETRY_OPTOUT="1", NUGET_PACKAGES=str(scratch / "packages"),
                       DOTNET_CLI_WORKLOAD_UPDATE_NOTIFY_DISABLE="true")
            sdks = subprocess.run([dotnet, "--list-sdks"], cwd=scratch, env=env,
                                  capture_output=True, text=True, timeout=30, check=True).stdout
            versions = re.findall(r"^(8\.0\.\d+)\s+\[([^\r\n]+)\]", sdks, re.MULTILINE)
            if not versions:
                self.skipTest("requires an installed .NET 8 SDK with local reference packs")
            version, sdk_dir = max(versions, key=lambda x: tuple(map(int, x[0].split("."))))
            sdk_dir = Path(sdk_dir)
            compiler = sdk_dir / version / "Roslyn/bincore/csc.dll"
            packs = sdk_dir.parent / "packs/Microsoft.NETCore.App.Ref"
            installed = [p for p in packs.glob("8.0.*") if re.fullmatch(r"8\.0\.\d+", p.name) and (p / "ref/net8.0").is_dir()]
            if not compiler.is_file() or not installed:
                self.skipTest("requires local .NET 8 compiler and reference pack")
            reference = max(installed, key=lambda p: tuple(map(int, p.name.split(".")))) / "ref/net8.0"
            # Invoke the SDK's compiler directly: no MSBuild, NuGet restore or
            # first-run migration mutex. A response file bounds Windows argv.
            binary = scratch / "Fixture.dll"
            response = scratch / "compile.rsp"
            args = ["/nologo", "/target:exe", "/langversion:latest", "/optimize+", "/deterministic+", "/nostdlib+",
                    f'/out:"{binary}"']
            args.extend(f'/reference:"{dll}"' for dll in sorted(reference.glob("*.dll")))
            args.extend(f'"{source}"' for source in sources)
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
            self.assertRegex(run.stdout, r"PASS Oracle observation grant: [1-9]\d+ checks; synthetic metadata only")
            print(run.stdout.strip())


if __name__ == "__main__":
    unittest.main(verbosity=2)
