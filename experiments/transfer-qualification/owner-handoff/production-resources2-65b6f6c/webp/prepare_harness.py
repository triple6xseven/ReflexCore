"""Reproduce the exact paired source modules and complete digest witness."""
import argparse,hashlib,pathlib,shutil,subprocess
P=pathlib.Path
HERE=P(__file__).resolve().parent
BEFORE='d425b8d8b0b0eaf33bbbf818b98eae97c13031cdcebb07fd0a36ec3ed34943ee'
AFTER='3dbe528dfab5a2154726f12943a72f8071b5977f9b3036844c0af5caa81366b5'
PATCH='ab77f45c6aa5db6e3ca2d81c9045d467e78921984dd1003583ae0ff7f0e30b58'
HASH_SOURCE='1d0b8d56c824046c9f5c8c8259402d1e1d79fb0fdb889595e48df2c0a639bf64'
HASH_EXTRACT='2e5b84cf22662edd27f1aa143f4281296cc0066d95c0d539ae8432b106156baf'
CALLER='77fd492bad439691b47f0bdf003bf0c85ce5ce255234633753002b99516f51df'
TARGET=P('src/browser_media/photo.rs')
def digest(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
    a=argparse.ArgumentParser()
    a.add_argument('--base',required=True,type=P);a.add_argument('--out',required=True,type=P)
    p=a.parse_args();source=p.base/TARGET
    patch=HERE/'webp-pinned-stream.patch';hs=p.base/'src/local_files.rs'
    assert digest(source)==BEFORE and digest(patch)==PATCH and digest(hs)==HASH_SOURCE
    assert digest(p.base/'src/browser_media.rs')==CALLER
    p.out.mkdir()
    temp=p.out/'source';file=temp/TARGET
    file.parent.mkdir(parents=True)
    shutil.copyfile(source,file)
    target=p.out/'harness'
    shutil.copytree(HERE/'harness',target)
    (target/'src/old').mkdir();(target/'src/new').mkdir()
    shutil.copyfile(file,target/'src/old/photo.rs')
    subprocess.run(['patch','--batch','-p1','-i',str(patch)],cwd=temp,check=True)
    assert digest(file)==AFTER
    shutil.copyfile(file,target/'src/new/photo.rs')
    text=hs.read_text();i=text.index('pub(crate) fn verify_sha256(')
    j=text.index('\npub(super) fn open(',i)
    witness=target/'src/hash_witness.rs'
    witness.write_text('use std::fs::File;\n'+text[i:j]+'\n')
    assert digest(witness)==HASH_EXTRACT
if __name__=='__main__':main()
