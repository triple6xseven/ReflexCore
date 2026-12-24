"""Append the Study 31 tests to an isolated copy of the exact reviewed spatial module."""
import argparse
import itertools
import json
import re
from hashlib import sha256
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
def run(fixture, receipt):
    with tempfile.TemporaryDirectory(prefix="voi-fields31-") as stage:
        root = Path(stage)
        for name in ("Cargo.toml", "Cargo.lock"):
            shutil.copyfile(fixture / name, root / name)
        shutil.copytree(fixture / "src", root / "src")
        spatial = root / "src/flow/world/spatial.rs"
        original, marker, _ = spatial.read_bytes().partition(b"#[cfg(test)]\nmod review_only_counterexample")
        if (not marker or sha256(original).hexdigest() !=
            "29f0efa7ad4360d9a30bcf94c56a484d2f02773897c9cfabfe8f91ba4df1e1c3" or
            sha256((spatial.parent / "row_motion.rs").read_bytes()).hexdigest() !=
            "028f0aad080a00ca1702823e4dd538e9ea333faef1dd056774c7c5087d3a91a8"):
            raise ValueError("Source differs from qualified main; do not silently rebaseline")
        spatial.write_bytes(original + (HERE / "paired_spatial.rs").read_bytes())
        completed = subprocess.run(["cargo","test","--locked","--offline","voi31::","--","--nocapture",
                                    "--test-threads=1"],cwd=root,check=True,capture_output=True,text=True)
        rows = [tuple(map(int,m.groups())) for m in re.finditer(
            r"VOI31_PAIR ([0-3]) ([0-3]) ([0-3]) ([0-3]) ([0-3])",completed.stdout)]
        if len(rows)!=64 or sorted(row[:3] for row in rows)!=list(itertools.product(range(4),repeat=3)):
            raise ValueError("Incomplete paired panel")
        docs=[]
        for a,b,c,x,y in sorted(rows):
            if (x,y) != (c if a==c else 0,c if b==c else 0):
                raise ValueError("Independent final field reconstruction disagrees")
            docs.append(dict(baseline_final=x or None, with_extra_final=y or None,
                        raw_neutral_labels=[a or None,b or None,c or None]))
        if receipt is not None:
            receipt.write_text("".join(json.dumps(doc,sort_keys=True,separators=(",",":"))+"\n" for doc in docs),encoding="utf-8")
        print(next(line for line in completed.stdout.splitlines() if "constructed_field_pairs=" in line))
        print(next(line for line in completed.stdout.splitlines() if "test result:" in line))
if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("study30_visual_fields",type=Path)
    p.add_argument("--receipt",type=Path,help="write deterministic per-branch receipts")
    args = p.parse_args()
    run(args.study30_visual_fields.resolve(),args.receipt)
