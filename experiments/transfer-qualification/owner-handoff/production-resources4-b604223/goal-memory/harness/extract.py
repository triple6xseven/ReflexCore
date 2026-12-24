"""Portable exact-source goal-memory key and routes SQL qualification.

Only the generic Memory implementation before lab functions is included.
The pin boundary is a synthetic fixture returning known digest/mismatch/error.
"""
import argparse,hashlib,pathlib,re
P=pathlib.Path
def cut(s,a,b):
    if s.count(a)!=1:raise ValueError(f'nonunique start {a}')
    i=s.index(a);j=s.index(b,i)
    return s[i:j]
def digest(b):return hashlib.sha256(b).hexdigest()
WRAPPER='''
pub(super) fn goal_hash(goal:&Goal)->Result<Vec<u8>> {
    GOAL_EXPR
    Ok(goal_key)
}
pub(super) fn keys(goal:&Goal)->Result<Vec<Vec<u8>>>{
    (0..goal.skills.len()).map(|slot| {
        let key=Memory::skill_key(goal,slot)?;
        let bytes:&[u8]=key.as_ref();
        Ok(bytes.to_vec())
    }).collect()
}
pub(super) fn key_batch(goal:&Goal)->Result<u64>{
    let mut total=0_u64;
    for slot in 0..goal.skills.len(){
        let key=Memory::skill_key(goal,slot)?;
        let bytes:&[u8]=key.as_ref();
        std::hint::black_box(bytes);
        total=total.wrapping_add(u64::from_le_bytes(bytes[..8].try_into().unwrap()));
    }
    Ok(total)
}
pub(super) fn memory(goal:&Goal)->Result<Memory>{
    let db=Connection::open_in_memory()?;
    db.execute_batch(ROUTES_DDL)?;
    Ok(Memory{db,goal_key:goal_hash(goal)?})
}
pub(super) fn rows(m:&Memory)->Result<Vec<(Vec<u8>,i64,Vec<u8>,i64,i64,i64)>>{
    let mut stmt=m.db.prepare("SELECT goal,slot,flow,passes,misses,touched FROM routes ORDER BY goal,slot")?;
    let rows=stmt.query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
pub(super) fn seed_legacy(m:&Memory,slot:i64,digest:&[u8],passes:i64,misses:i64)->Result<()>{
    m.db.execute("INSERT INTO routes VALUES(?1,?2,?3,?4,?5,1)",params![m.goal_key,slot,digest,passes,misses])?;
    Ok(())
}
pub(super) fn bad_row(m:&Memory,raw_key:&[u8],slot:i64,field:&str)->Result<()>{
    m.db.execute("INSERT OR REPLACE INTO routes VALUES(?1,?2,x'AB',1,1,1)",params![raw_key,slot])?;
    let sql=match field {
        "flow"=>"UPDATE routes SET flow='not a blob' WHERE goal=?1 AND slot=?2",
        "passes"=>"UPDATE routes SET passes=-1 WHERE goal=?1 AND slot=?2",
        "misses"=>"UPDATE routes SET misses=4294967296 WHERE goal=?1 AND slot=?2",
        _=>panic!("fixture field"),
    };
    m.db.execute(sql,params![raw_key,slot])?;
    Ok(())
}
pub(super) fn abort_record(m:&Memory)->Result<()>{
    m.db.execute_batch("CREATE TRIGGER stop_insert BEFORE INSERT ON routes BEGIN SELECT RAISE(ABORT,'owned fixture abort'); END;")?;
    Ok(())
}
'''
def memory(path):
    s=path.read_text()
    body=s[:s.index('const REPLAY_PER_ENVIRONMENT:')]
    goal=re.search(r'        let goal_key = .*?;\n',body).group().strip()
    ddl=re.search(r'"CREATE TABLE IF NOT EXISTS routes \(.*?WITHOUT ROWID;"',body,re.S).group()
    extra=WRAPPER.replace('GOAL_EXPR',goal).replace('ROUTES_DDL',ddl)
    if 'fn json_key(' in s:
        extra+='''pub(super) fn serializer_error(value:&impl serde::Serialize)->Result<Vec<u8>>{Ok(json_key(value,b"")?.to_vec())}\n'''
    else:
        extra+='''pub(super) fn serializer_error(value:&impl serde::Serialize)->Result<Vec<u8>>{Ok(Sha256::digest(serde_json::to_vec(value)?).to_vec())}\n'''
    return body+extra
if __name__=='__main__':
    p=argparse.ArgumentParser()
    for flag in ('base','candidate','root','out'):p.add_argument('--'+flag,type=P,required=True)
    a=p.parse_args();root=a.root/'src';out=a.out
    for name,file in [('before',a.base),('after',a.candidate)]:
        src=memory(file);target=out/f'{name}.rs';target.write_text(src);print(name,digest(file.read_bytes()),digest(target.read_bytes()))
    agent=(root/'agent.rs').read_text()
    types=cut(agent,'const SCHEMA: &str = "reflexcore.goal.v1"','fn read_goal(')
    # Exact Goal/validation source and only test-facing wrappers.
    (out/'agent.rs').write_text('''use serde::{Deserialize,Serialize};
use std::{collections::{HashMap,HashSet},path::{Path,Component}};
use crate::Result;
#[path="before.rs"] mod before;
#[path="after.rs"] mod after;
'''+types+'''
pub(crate) struct Fixture(Goal);
impl Fixture {
    pub(crate) fn new(raw:&str)->Result<Self>{Ok(Self(parse(raw)?))}
    pub(crate) fn serialized(&self)->Vec<u8>{serde_json::to_vec(&self.0).unwrap()}
    pub(crate) fn len(&self)->usize{self.0.skills.len()}
    pub(crate) fn goal_key(&self,optimized:bool)->Result<Vec<u8>>{if optimized{after::goal_hash(&self.0)}else{before::goal_hash(&self.0)}}
    pub(crate) fn keys(&self,optimized:bool)->Result<Vec<Vec<u8>>>{if optimized{after::keys(&self.0)}else{before::keys(&self.0)}}
    pub(crate) fn key_batch(&self,optimized:bool)->Result<u64>{if optimized{after::key_batch(&self.0)}else{before::key_batch(&self.0)}}
    pub(crate) fn exact_legacy_skill_key(&self,slot:usize)->Vec<u8>{
        use sha2::{Sha256,Digest};
        let skill=&self.0.skills[slot];
        let context=self.0.guard.as_ref().map(|g|(&g.window,&g.states[&skill.from],&g.states[&skill.to]));
        let json=serde_json::to_vec(&(&skill.id,skill.version.unwrap_or(1),&skill.from,&skill.to,context)).unwrap();
        let mut h=Sha256::new();h.update(b"reflexcore.skill-reliability.v1\\0");h.update(json);h.finalize().to_vec()
    }
    pub(crate) fn costs(&self)->Vec<u32>{self.0.skills.iter().map(|s|s.cost).collect()}
    pub(crate) fn reverse(&mut self){self.0.skills.reverse();}
    pub(crate) fn clone_fixture(&self)->Fixture{Fixture(self.0.clone())}
    pub(crate) fn change_id(&mut self,slot:usize,id:String){self.0.skills[slot].id=id}
    pub(crate) fn change_cost(&mut self,slot:usize,cost:u32){self.0.skills[slot].cost=cost;}
    pub(crate) fn change_flow(&mut self,slot:usize,flow:String){self.0.skills[slot].flow=flow;}
}
pub(crate) enum MemoryFixture{Before(before::Memory),After(after::Memory)}
impl MemoryFixture {
    pub(crate) fn new(goal:&Fixture,optimized:bool)->Result<Self>{if optimized{Ok(Self::After(after::memory(&goal.0)?))}else{Ok(Self::Before(before::memory(&goal.0)?))}}
    pub(crate) fn record(&mut self,g:&Fixture,slot:usize,flow:&[u8],passed:bool)->Result<()>{match self{Self::Before(m)=>m.record(&g.0,slot,flow,passed),Self::After(m)=>m.record(&g.0,slot,flow,passed)}}
    pub(crate) fn apply(&self,g:&mut Fixture,i:&mut crate::flow::Inputs)->Result<()>{match self{Self::Before(m)=>m.apply(&mut g.0,i),Self::After(m)=>m.apply(&mut g.0,i)}}
    pub(crate) fn rows(&self)->Result<Vec<(Vec<u8>,i64,Vec<u8>,i64,i64,i64)>>{match self{Self::Before(m)=>before::rows(m),Self::After(m)=>after::rows(m)}}
    pub(crate) fn seed_legacy(&self,slot:i64,digest:&[u8],passes:i64,misses:i64)->Result<()>{match self{Self::Before(m)=>before::seed_legacy(m,slot,digest,passes,misses),Self::After(m)=>after::seed_legacy(m,slot,digest,passes,misses)}}
    pub(crate) fn bad_row(&self,key:&[u8],slot:i64,field:&str)->Result<()>{match self{Self::Before(m)=>before::bad_row(m,key,slot,field),Self::After(m)=>after::bad_row(m,key,slot,field)}}
    pub(crate) fn abort_record(&self)->Result<()>{match self{Self::Before(m)=>before::abort_record(m),Self::After(m)=>after::abort_record(m)}}
}
pub(crate) fn serializer_error(v:&impl serde::Serialize,optimized:bool)->Result<Vec<u8>>{if optimized{after::serializer_error(v)}else{before::serializer_error(v)}}
''')
    flow=(root/'flow.rs').read_text()
    predicate=cut(flow,'#[derive(Clone, Debug, Deserialize, Serialize)]\n#[serde(deny_unknown_fields)]\npub(crate) struct ValuePredicate','pub(crate) struct GoalWindow')
    (out/'flow.rs').write_text('use serde::{Deserialize,Serialize};\n'+predicate+'''
// Test double only at the native pinned-input result boundary. The original
// Memory::apply and SQLite read/write SQL execute unchanged.
#[derive(Clone)]
pub(crate) enum KnownPin { Verified([u8;32]), Unverified, Error }
pub(crate) struct Prepared(Option<[u8;32]>);
impl Prepared{pub(crate) fn fingerprint(&self)->Option<&[u8]>{self.0.as_ref().map(|v|v.as_slice())}}
#[derive(Default)]
pub(crate) struct Inputs{pub(crate) entries:std::collections::BTreeMap<String,KnownPin>,pub(crate) calls:Vec<String>}
impl Inputs {pub(crate) fn pin(&mut self,path:&str)->crate::Result<Prepared>{
    self.calls.push(path.to_owned());
    match self.entries.get(path){
        Some(KnownPin::Verified(v))=>Ok(Prepared(Some(*v))),
        Some(KnownPin::Unverified)=>Ok(Prepared(None)),
        _=>Err("owned fixture pin failed".into()),
    }
}}
''')
    for name in ('agent.rs','flow.rs'):print(name,digest((out/name).read_bytes()))
