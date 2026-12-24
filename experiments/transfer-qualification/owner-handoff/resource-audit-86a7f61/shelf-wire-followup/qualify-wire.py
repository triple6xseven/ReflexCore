"""Generate exact base/streamed/follow-on render fixture without editing repo."""
import argparse,pathlib,subprocess
P=pathlib.Path
BASE='86a7f616e5687d5d364f6625624a842770183b58'
TARGET='src/batch/shelf/inventory/thumbnail.rs'
def main():
    a=argparse.ArgumentParser();a.add_argument('repo',type=P);a.add_argument('out',type=P);a.add_argument('--streamed',type=P,required=True,help='directory of Study29 PNG handoff');x=a.parse_args()
    base=subprocess.check_output(['git','-C',str(x.repo),'show',BASE+':'+TARGET]).decode()
    subprocess.run(['python3',str(x.streamed/'qualify.py'),str(x.repo),str(x.out)],check=True)
    file=x.out/'checkout'/TARGET
    streamed=file.read_text()
    subprocess.run(['git','apply','--check',str(P(__file__).with_name('shelf-wire-budget.patch').resolve())],cwd=x.out/'checkout',check=True)
    subprocess.run(['git','apply',str(P(__file__).with_name('shelf-wire-budget.patch').resolve())],cwd=x.out/'checkout',check=True)
    fixed=file.read_text()
    for n,s in [('before',base),('after',streamed),('fixed',fixed)]:
        s+='''
pub fn dimensions_only(w:usize,h:usize,bounds:(usize,usize))->(usize,usize) {
'''+('''    scaled_dimensions(w,h,bounds)
''' if n!='before' else '''    let (mw,mh)=bounds;
    let (tw,th)=if w<=mw && h<=mh {(w,h)} else if w*mh>=h*mw {(mw,(h*mw+w/2)/w)} else {((w*mh+h/2)/h,mh)};
    (tw.max(1),th.max(1))
''')+''' }
pub fn subject(ext:&str,bytes:Vec<u8>,w:u32,h:u32)->Checked<Vec<f32>>{Ok(subject_pixels(ext,bytes,w,h)?.0)}
'''
        (x.out/'src'/(n+'.rs')).write_text(s)
    (x.out/'src'/'main.rs').write_text(P(__file__).with_name('wire-fixture.rs').read_text())
if __name__=='__main__':main()
