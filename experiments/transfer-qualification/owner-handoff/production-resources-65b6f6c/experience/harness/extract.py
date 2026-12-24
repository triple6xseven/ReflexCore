"""Extract only portable experience-read types and exact query/aggregation functions.

No Windows identity detection, storage ownership, execution, or game code is included.
"""
import argparse, pathlib, hashlib
P=pathlib.Path
def section(s,a,b):
    if s.count(a)!=1: raise ValueError(f'nonunique start {a}')
    i=s.index(a);j=s.index(b,i)
    return s[i:j]
def extract(path):
    s=path.read_text()
    env=section(s,'#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]\n#[serde(deny_unknown_fields)]\nstruct Environment', 'impl Environment')
    identity=section(s,'#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]\n#[serde(deny_unknown_fields)]\npub(super) struct Identity','impl Identity')
    compatibility=section(s,'#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]\n#[serde(rename_all = "snake_case")]\nenum Compatibility','struct Provenance')
    constants=section(s,'const RETAIN:','#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]')
    start='// The common SQLite TEXT path' if '// The common SQLite TEXT path' in s else '// One SELECT gives every scope'
    query=section(s,start,'fn classify(')
    reporting=section(s,'#[derive(Default, Serialize)]\nstruct Counts','pub(super) fn inspect_many(')
    return ('use serde::{Deserialize, Serialize};\nuse serde_json::{json, Value};\nuse rusqlite::Connection;\nuse crate::Result;\n'+constants+env+identity+compatibility+query+reporting+
            'pub(super) fn read(db: &Connection, scopes: &[Identity], detailed: bool) -> Result<Vec<Value>> { inspect_rows(db, scopes, detailed) }\n'
            'pub(super) fn ddl() -> &'+"'static str { DDL }\n")
if __name__=='__main__':
    p=argparse.ArgumentParser()
    p.add_argument('--base',type=P,required=True)
    p.add_argument('--candidate',type=P,required=True)
    p.add_argument('--out',type=P,required=True)
    a=p.parse_args()
    for name,file in [('before',a.base),('after',a.candidate)]:
        out=a.out/f'{name}.rs'
        out.write_text(extract(file))
        print(name,hashlib.sha256(file.read_bytes()).hexdigest(),hashlib.sha256(out.read_bytes()).hexdigest())
