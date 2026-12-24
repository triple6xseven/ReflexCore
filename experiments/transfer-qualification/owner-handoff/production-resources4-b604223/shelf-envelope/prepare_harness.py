"""Reproduce exact source-derived envelope I/O from the pinned owner checkout."""
import argparse,hashlib,pathlib,shutil,subprocess,sys
P=pathlib.Path
HERE=P(__file__).resolve().parent
BEFORE='bcdd06f3a514447b32025e142b951d68ba340e506717221c8df59838d7b1f149'
AFTER='402ac774253680018e1fda62abf741b9c3984dbd7cdaf2eafe64e99022d9398d'
PATCH='1bd531bc877ba2bc776623580891eae2ef7a66b5c00f2a832d1f213b627f81ca'
TARGET=P('src/batch/shelf/inventory/store.rs')
def digest(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
    a=argparse.ArgumentParser()
    a.add_argument('--base',required=True,type=P);a.add_argument('--out',required=True,type=P)
    p=a.parse_args();source=p.base/TARGET
    patch=HERE/'streamed-catalog-envelope.patch'
    assert digest(source)==BEFORE and digest(patch)==PATCH
    p.out.mkdir()
    temp=p.out/'source';file=temp/TARGET
    file.parent.mkdir(parents=True)
    shutil.copyfile(source,file)
    before=p.out/'before.rs';shutil.copyfile(source,before)
    subprocess.run(['patch','--batch','-p1','-i',str(patch)],cwd=temp,check=True)
    assert digest(file)==AFTER
    harness=p.out/'harness';shutil.copytree(HERE/'harness',harness)
    subprocess.run([sys.executable,str(harness/'extract.py'),str(before.resolve()),str(file.resolve()),str((harness/'src').resolve())],check=True)
if __name__=='__main__':main()
