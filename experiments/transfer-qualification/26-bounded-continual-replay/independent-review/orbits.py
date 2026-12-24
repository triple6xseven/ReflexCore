"""Independent decision-orbit calculation using raw synthetic inputs, no outcomes."""
import argparse,sys
from pathlib import Path
import check26 as c
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--studies',type=Path,required=True);p.add_argument('--source',type=Path,required=True);a=p.parse_args()
    v=c.library(a.studies);sys.path.insert(0,str(a.source));import panel26
    _,e,single,double=panel26.historical(a.studies);cases,proof=panel26.build(a.studies)
    hist=[(e.case_manifest(x),n) for n,seq in ((1,single),(2,double)) for x in seq]
    prior=c.unique(v,[],hist);total=c.unique(v,[e.case_manifest(z) for z in cases],hist)
    c.require((len(hist),prior,total-prior)==(1520,1923,580),'unreproduced orbit count')
    print(f'{len(cases)} new cases; {total-prior} new distinct orbits; none in {prior} historical orbits ({len(hist)} cases)')
