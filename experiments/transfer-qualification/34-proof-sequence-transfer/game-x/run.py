"""Reproduce Study 34 pinned native/managed evidence on generated neutral fixtures only."""
import argparse
from hashlib import sha256
from pathlib import Path
import os,json,shutil,subprocess,tempfile

BASE="818ffb4a6892de26c8e8aa56ca924e1db98f4fa8"
HERE=Path(__file__).resolve().parent
SOURCES={
    "ui/OracleFocus.cs":"9b11f791086b8852b8310f4cf00dc36ab6a57de36579db205a11824ea6a6931f",
    "ui/OracleText.cs":"c5ed8076ab7b3f0c47093480c18d70f35e7a39c0cf081ff0448a9a53010d1eee",
    "ui/OracleFieldReview.cs":"bd1ed933b4fc9ab5dc7e0acc2bfda9c391b136b60db785c5a41d09d8476baa62",
    "ui/WindowTextReader.cs":"4b10b35ee83e286cdba7808c36562ccdc8710ef8b7d974d6636d46b8cb84a75e",
    "tools/ReflexVision-WindowSession.cs":"f7b4036dc8686a9cdc4c548b3a79723c264f40cf5a63acec66b29a786d46c094",
    "src/world/visual/labels.rs":"bf13764f2019f53b878dd781b2628aa502cac124bcc4b092c69250e752829ced",
    "src/world/visual/spatial.rs":"29f0efa7ad4360d9a30bcf94c56a484d2f02773897c9cfabfe8f91ba4df1e1c3",
    "src/world/visual/row_motion.rs":"028f0aad080a00ca1702823e4dd538e9ea333faef1dd056774c7c5087d3a91a8",
}
def run(repo,sdk,out):
    source={}
    for path,digest in SOURCES.items():
        b=subprocess.check_output(["git","-C",str(repo),"show",f"{BASE}:{path}"])
        if sha256(b).hexdigest()!=digest:raise ValueError(f"{path} differs")
        source[Path(path).name]=b.decode()
    def cut(name,first,last):
        v=source[name]
        start=v.index(first)
        return v[start:v.index(last,start)]
    with tempfile.TemporaryDirectory(prefix="voi-neutral34-") as stage:
        root=Path(stage)
        for file in ("Cargo.toml","Cargo.lock"):shutil.copyfile(HERE/file,root/file)
        world=root/"src/flow/world";world.mkdir(parents=True)
        (world/"row_motion.rs").write_text(source["row_motion.rs"])
        (world/"spatial.rs").write_text(source["spatial.rs"]+(HERE/"native.rs").read_text())
        (root/"src/lib.rs").write_text("""#![allow(dead_code)]
pub mod flow { pub mod world {
#[derive(Clone,Copy,PartialEq,Eq,Debug)] struct Geometry {width:u32,height:u32}
#[derive(Clone,Copy)] enum Signal {Live}
#[derive(Clone,Copy)] struct Packet {status:Signal, size:Geometry, generation:u64, sequence:u64,captured:i64,received:i64,marker:Option<()>}
#[derive(Clone,Copy)] struct FrameObservation {frame:Packet,observed:i64,accepted_at:std::time::Instant}
const MAX_AGE_100NS:i64=6_500_000;
mod labels { use serde::Serialize;"""+cut("labels.rs","#[derive(Debug, PartialEq, Eq, Serialize)]","fn bounds")+"""}
mod spatial;
}}
""")
        receipts=root/"native.json"
        subprocess.run(["cargo","test","--locked","--offline","--","--test-threads=1"],cwd=root,check=True,
                       env={**os.environ,"NEUTRAL_RECEIPTS":str(receipts)})
        dotnet=str(sdk/"dotnet")
        csc=next(sdk.glob("sdk/8.*/Roslyn/bincore/csc.dll"))
        refdir=next(sdk.glob("packs/Microsoft.NETCore.App.Ref/8.*/ref/net8.0"))
        # Pure managed checker extraction; only the hardware clock and native
        # presentation owner are fixture carriers, not Windows acceptance.
        frame=cut("ReflexVision-WindowSession.cs","    public sealed class VisionFrameInfo","    public enum VisionCaptureState")
        start=frame.index("        internal static long Now100ns()")
        end=frame.index("        public double AgeMilliseconds",start)
        frame=frame[:start]+"""        internal static long FixtureNow;
        internal static long Now100ns() => FixtureNow;
"""+frame[end:]
        (root/"Frame.cs").write_text("using System; using System.IO; namespace ReflexCore.Vision { public enum VisionCaptureState { Live=0 }\n"+frame+"}\n")
        reader=cut("WindowTextReader.cs","    internal sealed class Word","    internal sealed class Comparison")
        reader+="""    internal sealed class Reading { public Word[] labels {get;set;} public Layout spatial {get;set;} public bool clipped {get;set;} public int rejected {get;set;} }
    readonly bool countersOnly = false;
    VisionFrameInfo prior;
    int priorCount;
    byte[] evidencePixels;
    internal VisionFrameInfo Evidence {get;private set;}
    internal Reading Result {get;private set;}
    internal void FixtureReceipt(VisionFrameInfo frame,VisionFrameInfo predecessor,Reading r,byte[] pixels,int count) {
       prior=predecessor; priorCount=count; ValidateLayout(r,frame); Evidence=frame; Result=r; evidencePixels=pixels;
    }
"""
        reader+=cut("WindowTextReader.cs","    void ValidateLayout","    // A window can stop repainting")
        reader+=cut("WindowTextReader.cs","    internal bool Unchanged","    void Fail")
        (root/"Reader.cs").write_text("using System; using System.IO; using System.Linq; using ReflexCore.Vision; namespace ReflexCore.Studio { internal sealed class WindowTextReader {\n"+reader+"}}\n")
        exact=cut("OracleFieldReview.cs","    internal sealed class Pair","    internal static string LocalModel")
        exact+=cut("OracleFieldReview.cs","    internal readonly Pair[] Items","    internal string Request")
        (root/"Review.cs").write_text("using System; using System.Linq; using System.Collections.Generic; using ReflexCore.Vision; namespace ReflexCore.Studio { internal sealed class OracleFieldReview {\n"+exact+"}}\n")
        (root/"View.cs").write_text("""using ReflexCore.Vision; using ReflexCore.Studio; namespace ReflexCore.Studio {
internal sealed class ReviewView {
 internal FakeFocus focus=new(); internal FakeToggle inspect=new(){IsChecked=true}, counters=new(){IsChecked=false};
 internal VisionFrameInfo displayed,drawn;
 internal WindowTextReader reader;
 internal FakeSession session;
 internal const int FreshMs=650;
 internal bool Check() => CanReview();
"""+cut("OracleFocus.cs","        bool CanReview()","        bool CheckReview")+"}}\n")
        shutil.copyfile(HERE/"Witness.cs",root/"Witness.cs")
        target=root/"Witness.dll"
        env={**os.environ,"DOTNET_CLI_HOME":str(root/"dotnet-home"),"DOTNET_CLI_TELEMETRY_OPTOUT":"1","DOTNET_SKIP_FIRST_TIME_EXPERIENCE":"1"}
        subprocess.run([dotnet,str(csc),"-nologo","-noconfig","-nostdlib","-target:exe","-langversion:latest","-out:"+str(target)]+
                       ["-r:"+str(f) for f in sorted(refdir.glob("*.dll"))]+[str(f) for f in sorted(root.glob("*.cs"))],env=env,cwd=root,check=True)
        (root/"Witness.runtimeconfig.json").write_text(json.dumps({"runtimeOptions":{"tfm":"net8.0","framework":{"name":"Microsoft.NETCore.App","version":"8.0.0"}}}))
        output=subprocess.check_output([dotnet,str(target),str(receipts)],env=env,cwd=root)
        print(output.decode(),end="")
        if out is not None:
            out.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(receipts,out/"native.json")
            (out/"managed.jsonl").write_bytes(output)
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("repo",type=Path);p.add_argument("dotnet_sdk",type=Path);p.add_argument("--out",type=Path)
    a=p.parse_args();run(a.repo.resolve(),a.dotnet_sdk.resolve(),a.out.resolve() if a.out else None)
