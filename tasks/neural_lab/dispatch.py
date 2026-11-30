"""Offline one-pass dispatch evaluation. Only prior qualified profiles are eligible."""
from dataclasses import dataclass
import argparse
import json
import math
from pathlib import Path


@dataclass(frozen=True)
class Profile:
    digest: str
    contract: str
    minimum_bytes: int
    maximum_bytes: int
    milliseconds: tuple
    qualified: bool


def select(profiles,contract,packet_bytes,resident,remaining_ms,available,commit,deterministic):
    if deterministic: return None,"native"
    if not (available>=1536*1024**2 and commit>=2048*1024**2):return None,"resource_pressure"
    candidates=[]
    for p in profiles:
        if not (p.qualified and p.contract==contract and p.digest==resident
                and p.minimum_bytes<=packet_bytes<=p.maximum_bytes):continue
        cost=p.milliseconds[0]+p.milliseconds[1]*(packet_bytes-1500)/100
        if math.isfinite(cost) and 0<cost<=remaining_ms:candidates.append((cost,p.digest))
    return (min(candidates)[1],"selected") if candidates else (None,"abstain")


if __name__=="__main__":
    cli=argparse.ArgumentParser()
    cli.add_argument("fit",type=Path)
    opt=cli.parse_args()
    rows=json.loads(opt.fit.read_text())["profiles"]
    # Archived fits originate from an older Focused prompt. Do not mark either as
    # qualified for the later Focused protocol or the bilingual / Deep contracts.
    profiles=[Profile(r["digest"],"archived-focused",0,4096,tuple(r["fit"]),False) for r in rows]
    assert select(profiles,"deep-v1",1500,profiles[0].digest,5000,2**31,2**32,False)==(None,"abstain")
    from dataclasses import replace
    fake=replace(profiles[0],qualified=True,contract="synthetic",minimum_bytes=1400,maximum_bytes=1600)
    args=([fake],"synthetic",1500,fake.digest,5000,2**31,2**32)
    assert select(*args,False)==(fake.digest,"selected")
    assert select(*args,True)==(None,"native")
    for idx,val in [(1,"foreign"),(2,8192),(3,None),(4,1),(5,0),(6,0)]:
        one=list(args);one[idx]=val
        assert select(*one,False)[0] is None
    print("Historical Deep admission: abstain. Eight synthetic decisions passed.")
