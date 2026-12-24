"""Reproduce the neutral ROI study with checked-in upstream pure functions in a temporary crate."""
import argparse
from hashlib import sha256
from pathlib import Path
import shutil
import subprocess
import tempfile

BASE="876a17c52a0aea6b606e592926479a16480b7e88"
HERE=Path(__file__).resolve().parent
SOURCES={
    "src/vision/rvf1.rs":"f6a650f09ec302922090e2152125f2aa45bfcdcea3d6554a42e0353d9a145740",
    "src/world/visual/row_motion.rs":"028f0aad080a00ca1702823e4dd538e9ea333faef1dd056774c7c5087d3a91a8",
    "src/world/visual/spatial.rs":"29f0efa7ad4360d9a30bcf94c56a484d2f02773897c9cfabfe8f91ba4df1e1c3",
    "src/world/visual/labels.rs":"bf13764f2019f53b878dd781b2628aa502cac124bcc4b092c69250e752829ced",
    "src/world/visual.rs":"dc42b8e7229d44fe0997fa8fa087e255de765fb2422d6859753fc47de5caca6f"
}

def run(repo):
    source={}
    for path, digest in SOURCES.items():
        raw=subprocess.check_output(["git","-C",str(repo),"show",f"{BASE}:{path}"])
        if sha256(raw).hexdigest()!=digest:
            raise ValueError(f"{path} differs from pinned study")
        source[Path(path).name]=raw.decode()
    def cut(name, first, last):
        return source[name][source[name].index(first):source[name].index(last,source[name].index(first))]
    with tempfile.TemporaryDirectory(prefix="voi-roi32-") as stage:
        root=Path(stage)
        for file in ("Cargo.toml","Cargo.lock"):
            shutil.copyfile(HERE/file,root/file)
        world=root/"src/flow/world"
        world.mkdir(parents=True)
        for path in ("row_motion.rs","rvf1.rs"):
            (world/path).write_text(source[path],encoding="utf-8")
        (world/"spatial.rs").write_text(source["spatial.rs"]+(HERE/"spatial_tests.rs").read_text(),encoding="utf-8")
        # No Windows recognition/model/capture is invoked. Extract only the existing
        # generic label geometry, scaled grayscale preparation, and ROW binding parser.
        (world/"labels.rs").write_text(
            "use super::{Geometry,Entity};\nuse serde::Serialize;\nuse std::io::{self, Read};\n"+
            cut("labels.rs","#[derive(Debug, PartialEq, Eq, Serialize)]","#[derive(Default, Serialize)]")+
            cut("labels.rs","fn read_binding","fn validate")+
            (HERE/"prepare_tests.rs").read_text(),encoding="utf-8")
        (root/"src/lib.rs").write_text(
            """#![allow(dead_code)]
pub mod flow { pub mod world {
use serde::Serialize;
use std::io::{self,Read};
use std::time::Instant;
mod rvf1;
use rvf1::{Header, Signal, HEADER_LEN};
mod labels;
mod spatial;
// Mock carrier: identity and stream fields used by Native Gate, nothing else.
#[derive(Clone, Debug, PartialEq, Eq)] struct Entity { id:String, generation:String }
struct Stream { id:String, entity:Entity }
const MAX_AGE_100NS:i64=6_500_000;
"""+cut("visual.rs","#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]","#[path = \"visual/evidence.rs\"]")+
           (HERE/"gate_tests.rs").read_text()+"\n}}\n",encoding="utf-8")
        # Native geometry/gate/parser plus spatial and crop-preprocessing tests.
        subprocess.run(["cargo","test","--locked","--offline","--","--nocapture","--test-threads=1"],cwd=root,check=True)
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("repo",type=Path,help="local Git repo containing the pinned source commit")
    run(p.parse_args().repo)
