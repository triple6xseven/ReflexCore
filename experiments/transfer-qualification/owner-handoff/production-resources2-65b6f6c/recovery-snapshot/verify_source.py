"""Compare the portable helper to its exact source, using a local source checkout."""
import hashlib
from pathlib import Path
import sys
import subprocess
import tempfile

base = "65b6f6cc73829d8c43834f1a9244beb88e55a288"
here = Path(__file__).resolve().parent
repo = Path(sys.argv[1]).resolve()
source = subprocess.check_output(["git", "-C", str(repo), "show", f"{base}:src/dev_context.rs"])
assert hashlib.sha256(source).hexdigest() == "109fd30feb448d7f2b475ce5f6d56dde6126d20dc280c3e9a9900120cab10ac7"
with tempfile.TemporaryDirectory() as d:
    p = Path(d) / "src"
    p.mkdir()
    target = p / "dev_context.rs"
    target.write_bytes(source)
    subprocess.run(["git", "apply", str(here / "recovery-snapshot.patch")], cwd=d, check=True)
    data = target.read_bytes()
    assert hashlib.sha256(data).hexdigest() == "7c7cac7445515f94f33947316bdae5d92e76b7b1e4830f87ea9369c4d82cd04c"
    patched = target.read_text()
    helper = patched[patched.index("fn snapshot_digest("):patched.index("pub(crate) fn run(")]
    tests = patched[patched.index("#[cfg(test)]\nmod snapshot_digest_tests"):]
    portable = "use sha2::{Sha256, Digest};\ntype Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;\n" + helper.replace("fn snapshot_digest", "pub fn snapshot_digest", 1) + "\n#[cfg(test)] use serde_json::json;\n" + tests
    assert (here / "bench/src/candidate.rs").read_text() == portable
print("exact pinned source, patch endpoint and portable helper/tests verified")
