use serde::{Deserialize,Serialize};
use std::{collections::{HashMap,HashSet},path::{Path,Component}};
use crate::Result;
#[path="before.rs"] mod before;
#[path="after.rs"] mod after;
const SCHEMA: &str = "reflexcore.goal.v1";
const GUARDED_SCHEMA: &str = "reflexcore.goal.v2";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Goal {
    schema: String,
    name: String,
    initial_state: String,
    goal_state: String,
    skills: Vec<Skill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    guard: Option<GoalGuard>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct GoalGuard {
    window: String,
    states: HashMap<String, crate::flow::ValuePredicate>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Skill {
    id: String,
    from: String,
    to: String,
    flow: String,
    #[serde(default = "default_cost")]
    cost: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    version: Option<u32>,
}

fn default_cost() -> u32 {
    1
}

fn valid_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 80
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn safe_flow_path(path: &str) -> bool {
    if path == "demo" {
        return true;
    }
    let file = Path::new(path);
    if file.is_absolute() || file.extension().and_then(|x| x.to_str()) != Some("json") {
        return false;
    }
    let mut components = file.components();
    let allowed_prefix = matches!(
        components.next(),
        Some(Component::Normal(root)) if root == "examples" || root == "tasks"
    );
    allowed_prefix
        && components.next().is_some()
        && file
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn validate(goal: &Goal) -> Result<()> {
    match (goal.schema.as_str(), &goal.guard) {
        (SCHEMA, None) => {}
        (GUARDED_SCHEMA, Some(guard)) => {
            if guard.window.trim().is_empty() || guard.window.len() > 512
                || !guard.states.contains_key(&goal.initial_state)
                || !guard.states.contains_key(&goal.goal_state)
                || guard.states.iter().any(|(id, p)| !valid_id(id)
                    || p.automation_id.trim().is_empty() || p.automation_id.len() > 512
                    || p.equals.len() > 4096 || p.equals.contains('\0') || p.automation_id.contains('\0')) {
                return Err("Invalid guarded Goal state contract".into());
            }
        }
        _ => return Err("Unsupported goal manifest schema or missing guard contract".into()),
    }
    for id in [&goal.name, &goal.initial_state, &goal.goal_state] {
        if !valid_id(id) {
            return Err("Goal or state identifier is invalid".into());
        }
    }
    if goal.skills.is_empty() || goal.skills.len() > 2048 {
        return Err("Goal requires 1..2048 skills".into());
    }
    let mut ids = HashSet::new();
    for skill in &goal.skills {
        if !valid_id(&skill.id) || !valid_id(&skill.from) || !valid_id(&skill.to) {
            return Err("Skill identifier or state is invalid".into());
        }
        if !ids.insert(&skill.id) {
            return Err("Skill identifiers must be unique".into());
        }
        if skill.from == skill.to {
            return Err("A skill must change the symbolic state".into());
        }
        if !(1..=10_000).contains(&skill.cost) {
            return Err("Skill cost must be 1..10000".into());
        }
        if !safe_flow_path(&skill.flow) {
            return Err("Skill flow must be 'demo' or an examples/tasks JSON path".into());
        }
        if skill.version == Some(0) {
            return Err("Skill version must be positive".into());
        }
        if goal.guard.as_ref().is_some_and(|guard| skill.flow == "demo"
            || !guard.states.contains_key(&skill.from) || !guard.states.contains_key(&skill.to)) {
            return Err("Guarded skills require an explicit Flow and both state predicates".into());
        }
    }
    Ok(())
}

fn parse(source: &str) -> Result<Goal> {
    let value: Goal = serde_json::from_str(source)?;
    validate(&value)?;
    Ok(value)
}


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
        let mut h=Sha256::new();h.update(b"reflexcore.skill-reliability.v1\0");h.update(json);h.finalize().to_vec()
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
