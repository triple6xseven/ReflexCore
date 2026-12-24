"""Extract exact pure evaluation scoring/identity functions; omit live ledger IO."""
from pathlib import Path
r=Path(__file__).resolve().parent
tests=(r/'source-tests.rs').read_text()
fixture=tests[tests.index('fn digest_number'):tests.index('#[test]')]
for name,source in [('baseline','before.rs'),('direct','final.rs'),('candidate','after.rs')]:
    s=(r/source).read_text()
    native_tests=s[s.index('#[cfg(test)]\nmod identity_contract_tests'): ] if name=='direct' else ''
    a=s.index('fn read_scored(')
    b=s.index('#[derive(Deserialize)]\n#[serde(deny_unknown_fields)]\nstruct Transfer {',a)
    c=s.index('pub(crate) fn inspect_admission(',b)
    s=s[:a]+s[b:c]
    s+=fixture+'''
pub fn identify(value:&impl Serialize)->Result<String>{identity(value)}
pub struct Harness { manifest:Manifest, receipts:Vec<Receipt>, witness:Vec<String> }
impl Harness{
    pub fn new(final_stage:bool,variant:usize)->Self{
        let (manifest,mut receipts)=fixture(if final_stage{Stage::Final}else{Stage::Validation});
        let witness=receipts.iter().map(|r|format!("{:x}",Sha256::digest(serde_json::to_vec(r).unwrap()))).collect();
        match variant{
            0=>{},
            1=>{receipts[1].choice=Some(Choice::Copy);receipts[5].ledger_attempt=receipts[7].ledger_attempt;receipts.truncate(receipts.len()-2);},
            2=>{let r=receipts[3].clone();receipts.push(r);receipts[9].manifest=digest_number(999);receipts[11].outcome=Outcome::Interrupted;receipts[11].choice=None;receipts[11].output_sha256=None;},
            3=>{receipts[1].outcome=Outcome::Malformed;receipts[1].choice=None;receipts[13].input_sha256=digest_number(3000);},
            _=>panic!("variant"),
        }
        Self{manifest,receipts,witness}
    }
    pub fn all(&self)->Vec<String>{
        let mut v=vec![identity(&self.manifest).unwrap(),identity(&self.manifest.cases).unwrap(),identity(&self.manifest.base).unwrap(),identity(&self.manifest.candidate).unwrap()];
        v.extend(self.receipts.iter().map(|r|identity(r).unwrap()));
        v
    }
    pub fn hash_all(&self){
        std::hint::black_box(identity(&self.manifest).unwrap());
        std::hint::black_box(identity(&self.manifest.cases).unwrap());
        std::hint::black_box(identity(&self.manifest.base).unwrap());
        std::hint::black_box(identity(&self.manifest.candidate).unwrap());
        for r in &self.receipts{std::hint::black_box(identity(r).unwrap());}
    }
    fn score(&self)->Report{
        evaluate(&self.manifest,&self.receipts,|r|{
            let p=identity(r)?;
            Ok(self.witness.get(r.ledger_attempt.saturating_sub(1)as usize)==Some(&p))
        }).unwrap()
    }
    pub fn report_json(&self)->String{serde_json::to_string(&self.score()).unwrap()}
    pub fn evaluate_with_digest(&self){std::hint::black_box(self.score());}
}
#[cfg(test)]
mod original_tests {
'''+tests+'\n}\n'
    (r/'harness'/'src'/f'{name}.rs').write_text(s+native_tests)
