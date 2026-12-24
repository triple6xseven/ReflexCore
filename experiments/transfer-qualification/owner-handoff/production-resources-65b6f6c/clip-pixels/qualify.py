"""Generate exact before/after CLIP pixel preprocessing test fixture."""
from pathlib import Path
import argparse,subprocess
BASE="65b6f6cc73829d8c43834f1a9244beb88e55a288"
TARGET="src/vision/clip/pixels.rs"
def main():
    a=argparse.ArgumentParser();a.add_argument("repo",type=Path);a.add_argument("out",type=Path);x=a.parse_args()
    base=subprocess.check_output(["git","-C",str(x.repo),"show",BASE+":"+TARGET])
    x.out.mkdir(parents=True,exist_ok=False);source=x.out/"src";source.mkdir()
    checkout=x.out/"checkout";p=checkout/TARGET;p.parent.mkdir(parents=True);p.write_bytes(base)
    ref=Path(__file__).parent
    patch=(ref/"center-rgb.patch").resolve()
    for args in (["--check"],[]):subprocess.run(["git","apply",*args,str(patch)],cwd=checkout,check=True)
    (source/"before.rs").write_bytes(base);(source/"after.rs").write_bytes(p.read_bytes())
    (source/"main.rs").write_bytes((ref/"fixture.rs").read_bytes())
    (x.out/"Cargo.toml").write_text('[package]\nname="clip-pixel-equivalence"\nversion="0.1.0"\nedition="2021"\n[profile.release]\nopt-level=3\n')
    with (x.out/"Cargo.toml").open("a") as f: f.write("\n[target.'cfg(target_os = \"linux\")'.dependencies]\nlibc=\"=0.2.191\"\n")
if __name__=="__main__":main()
