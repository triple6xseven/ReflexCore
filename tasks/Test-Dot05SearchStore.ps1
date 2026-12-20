# Manual Windows fixture. Review base: 0f9a77323af183b7f49fe011ed78fc173322a0cd.
param([Parameter(Mandatory)][string]$Executable, [Parameter(Mandatory)][string]$FixtureParent)
$ErrorActionPreference = 'Stop'
$exe = (Get-Item -LiteralPath $Executable).FullName
$parent = (Get-Item -LiteralPath $FixtureParent).FullName
$fixture = Join-Path $PSScriptRoot 'Test-FileIntelligence-SearchSession.py'
@'
from pathlib import Path
from types import SimpleNamespace
import runpy
import sys
import tempfile

h = SimpleNamespace(**runpy.run_path(sys.argv[1]))
exe, parent = map(Path, sys.argv[2:])
h.fixture.check_parents(parent)
with tempfile.TemporaryDirectory(prefix="dot05-search-", dir=parent) as tmp:
    profile = Path(tmp)
    store = profile / "ReflexCore" / "file-intelligence"
    db = store / "index.sqlite3"
    workspace = SimpleNamespace(profile=profile, active_workers=set())
    with h.SearchSession(workspace, exe) as worker:
        query = {"query_id": 1, "query": {"scope": 1, "generation": 1}}
        worker.request(query)
        h.expect_refusal(worker)
        h.fixture.require(not (profile / "ReflexCore").exists(),
                          "Searching an absent index created private storage")
        store.mkdir(parents=True)
        db.touch(exist_ok=False)
        query["query_id"] = 2
        worker.request(query)
        h.expect_refusal(worker)
        h.fixture.require(db.stat().st_size == 0 and list(store.iterdir()) == [db],
                          "Searching an empty index initialized or extended it")
print("PASS: stale search refused; absent and empty stores unchanged")
'@ | py -3 -I -B - $fixture $exe $parent
if ($LASTEXITCODE -ne 0) { throw "Dot05 search-store regression failed ($LASTEXITCODE)" }
