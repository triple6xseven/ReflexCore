"""Public documentation targets must exist in the exact-case Git inventory."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
SHELL = "powershell.exe" if os.name == "nt" else shutil.which("pwsh")
CHECK = """
$ErrorActionPreference='Stop'
. (Join-Path $env:CHECKOUT 'tools/ReflexCore-DocumentationLinks.ps1')
$files=@(Get-ReflexTrackedPaths $env:FIXTURE)
$page=Join-Path $env:FIXTURE 'docs/Help.md'
foreach($case in (ConvertFrom-Json $env:CASES)){
    [IO.File]::WriteAllText($page,"[Target]($($case.url))")
    try { Assert-ReflexDocumentationLinks $env:FIXTURE $files }
    catch {
        if($case.ok -or !$_.Exception.Message.StartsWith('Broken local link in docs/Help.md:')){throw}
        continue
    }
    if(!$case.ok){throw "Accepted unpublished path: $($case.url)"}
}
exit 0
"""


@unittest.skipUnless(SHELL, "requires Windows PowerShell or pwsh")
class DocumentationLinks(unittest.TestCase):
    def test_exact_published_paths(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            docs = root / "docs"
            docs.mkdir()
            page = docs / "Help.md"
            page.touch()
            target = docs / "Café note.txt"
            target.touch()
            retired = docs / "retired.txt"
            retired.touch()
            # Both bad targets exist on disk even on case-sensitive runners.
            unpublished = docs / "local-only.txt"
            unpublished.touch()
            negative_dir = docs / "scratch"
            negative_dir.mkdir()
            subprocess.run(["git", "init", "-q", "--template=", temp], check=True)
            subprocess.run(["git", "-C", temp, "add", "--", "docs/Help.md", "docs/Café note.txt", "docs/retired.txt"], check=True)
            retired.unlink()
            # On Windows the lowercase spelling already resolves; on Linux make
            # it exist too, to exercise the Git check rather than ENOENT.
            (docs / "café note.txt").touch(exist_ok=True)
            cases = [
                ("./Caf%C3%A9%20note.txt#details", True),
                ("../docs/", True), ("../", True), ("#details", True),
                ("https://example.invalid/document", True),
                ("local-only.txt", False), ("scratch/", False),
                ("caf%C3%A9%20note.txt", False), ("Caf%C3%A9%20note.txt/", False),
                ("retired.txt", False), ("missing.md", False), ("../../outside.md", False),
            ]
            result = subprocess.run(
                [SHELL, "-NoProfile", "-NonInteractive", "-Command", CHECK],
                env={**os.environ, "CHECKOUT": str(ROOT), "FIXTURE": temp,
                     "CASES": json.dumps([{"url": url, "ok": ok} for url, ok in cases])},
                capture_output=True, timeout=30,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
