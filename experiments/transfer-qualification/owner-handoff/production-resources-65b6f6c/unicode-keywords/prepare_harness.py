"""Reproduce the exact extracted source pair from the pinned owner's checkout."""
import argparse,hashlib,pathlib,shutil,subprocess
P=pathlib.Path
HERE=P(__file__).resolve().parent
BEFORE='993e13cf72a9b4838caa3c81bfdaa3d4c1de987255c837b44550683babca0116'
AFTER='86f7a1d653ca027ae8e92f906d5c6a9efea280d6e2c70e48bdf8d5a9c9fa1a6c'
PATCH='6751eb125eec7e6a7cf68ecb998822a32f929224212a15546942d915123f5891'
TARGET=P('src/file_intelligence/keywords.rs')
def digest(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
    a=argparse.ArgumentParser()
    a.add_argument('--base',required=True,type=P);a.add_argument('--out',required=True,type=P)
    p=a.parse_args();source=p.base/TARGET
    patch=HERE/'unicode-keyword-memo.patch'
    assert digest(source)==BEFORE and digest(patch)==PATCH
    p.out.mkdir()
    temp=p.out/'source';file=temp/TARGET
    file.parent.mkdir(parents=True)
    shutil.copyfile(source,file)
    target=p.out/'harness'
    shutil.copytree(HERE/'harness',target)
    shutil.copyfile(file,target/'src/before.rs')
    subprocess.run(['patch','--batch','-p1','-i',str(patch)],cwd=temp,check=True)
    assert digest(file)==AFTER
    shutil.copyfile(file,target/'src/after.rs')
if __name__=='__main__':main()
