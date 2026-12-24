"""Reproduce the exact original/candidate JS pair in a new scratch directory."""
import argparse,hashlib,pathlib,shutil,subprocess
P=pathlib.Path
HERE=P(__file__).resolve().parent
PATCH='f7d4501b94fcf9ad3c1ec6e4a29e43dbbeb0a7e401e7feeedf68dd525529a4d3'
FILES={
 'document.js':('16978def6af7b9c8cd5a48ab5998fb8fc1468395a1eb04913ddb1d2e604ed9bd','9d2f43def397daa00314f8fe7b696cf504e5a98193f2d10e646510a6b78d3e71'),
 'disclosure-document.js':('ca31ce459b7ad15a297f1c01e5b765689e3beb69869fb2a20e9d450bceb27b6c','22cbb5bc26dfd0851d5d038916921dbd0769a282b142041ca23808effaca2713'),
}
def digest(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
    a=argparse.ArgumentParser()
    a.add_argument('--base',required=True,type=P);a.add_argument('--out',required=True,type=P)
    p=a.parse_args();patch=HERE/'bounded-dom-text.patch'
    assert digest(patch)==PATCH
    p.out.mkdir()
    temp=p.out/'source';base=temp/'browser/chrome';base.mkdir(parents=True)
    harness=p.out/'harness';shutil.copytree(HERE/'harness',harness)
    (harness/'before').mkdir();(harness/'after').mkdir()
    for name,(before,after) in FILES.items():
        src=p.base/'browser/chrome'/name;assert digest(src)==before
        shutil.copyfile(src,base/name);shutil.copyfile(src,harness/'before'/name)
    subprocess.run(['patch','--batch','-p1','-i',str(patch)],cwd=temp,check=True)
    for name,(before,after) in FILES.items():
        assert digest(base/name)==after
        shutil.copyfile(base/name,harness/'after'/name)
if __name__=='__main__':main()
