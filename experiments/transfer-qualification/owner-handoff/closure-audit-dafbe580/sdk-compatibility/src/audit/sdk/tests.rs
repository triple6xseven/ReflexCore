use super::*;
use serde_json::json;
use crate::audit::saved_text::Adapter;
fn manifest(profile:Profile)->Value{
    let (skill,binding)=current_binding().unwrap();
    json!({"schema":SCHEMA,"packages":[{
        "id":"example.package","version":1,"runtime_contract":ABI,
        "provenance":{"publisher":"example.publisher","source_revision":"a".repeat(40)},
        "dependencies":[],
        "skill":{"id":"example.verify","version":1,
            "operation":{"id":skill.id,"version":skill.version},
            "binding":binding,"inputs":["owned_saved_file","expected_text"],
            "outputs":profile.outputs(),"capabilities":skill.requires,
            "verifier":{"id":skill.verifier,"version":saved_text::VERIFIER_VERSION},
            "preconditions":["owned_nonactivating_fixture","runtime_generated_inputs"],
            "expected_effect":profile,
            "restrictions":{"owned_fixture_only":true,"nonactivating":true,"trials_per_run":profile.trials(),"max_artifact_bytes":saved_text::LIMIT}
        }
    }]})
}
fn parse_value(v:&Value)->Result<BTreeMap<String,Resolved>>{parse(&serde_json::to_vec(v)?)}
fn good(profile:Profile)->Resolved{
   parse_value(&manifest(profile)).unwrap().remove("example.package").unwrap()
}
#[test]
fn allowed_profiles_exact_contract_and_routing(){
  for p in [Profile::VerifiedMatch,Profile::VerifiedMatchWithNegativeControl]{
    let resolved=good(p);
    let digest=resolved.digest().unwrap();
    let value=serde_json::to_value(&resolved).unwrap();
    assert!(Resolved::valid_key(&value,"sdk.example.verify").unwrap());
    assert!(Resolved::is_current(&value).unwrap());
    assert!(!Resolved::valid_key(&value,"sdk.other.verify").unwrap());
    let mut negative=None;
    crate::flow::CALLS.with(|c|c.set(0));
    let evidence=select_effect(Some(&resolved),current_binding().unwrap().1,"synthetic-run",&mut negative).unwrap();
    assert!(evidence.matches_qualification("synthetic-run",true));
    assert_eq!(crate::flow::CALLS.with(|c|c.get()),usize::from(p.trials()));
    assert_eq!(negative.is_some(),p.trials()==2);
    assert_eq!(digest.len(),64);
  }
}
#[test]
fn deny_broader_or_wrong_contract(){
 let baseline=manifest(Profile::VerifiedMatch);
 let variants=[
  ("/packages/0/runtime_contract",json!("different")),
  ("/packages/0/skill/operation/id",json!("other.operation")),
  ("/packages/0/skill/operation/version",json!(2)),
  ("/packages/0/skill/binding/adapter",json!(Adapter::Notepad)),
  ("/packages/0/skill/binding/adapter_version",json!(2)),
  ("/packages/0/skill/binding/contract_version",json!(2)),
  ("/packages/0/skill/binding/backend",json!("unchecked")),
  ("/packages/0/skill/verifier/id",json!("other.verifier")),
  ("/packages/0/skill/verifier/version",json!(2)),
  ("/packages/0/skill/capabilities",json!(["read","verify","publish"])),
  ("/packages/0/skill/capabilities",json!(["read"])),
  ("/packages/0/skill/inputs",json!(["owned_saved_file","any_path"])),
  ("/packages/0/skill/outputs",json!(["arbitrary_output"])),
  ("/packages/0/skill/preconditions",json!([])),
  ("/packages/0/skill/restrictions/owned_fixture_only",json!(false)),
  ("/packages/0/skill/restrictions/nonactivating",json!(false)),
  ("/packages/0/skill/restrictions/max_artifact_bytes",json!(saved_text::LIMIT+1)),
  ("/packages/0/skill/restrictions/trials_per_run",json!(2)),
  ("/packages/0/skill/id",json!("artifact.verify_saved_text")),
  ("/packages/0/skill/id",json!("sdk.shadow"))
 ];
 for (path,value) in variants{
   let mut input=baseline.clone();
   *input.pointer_mut(path).unwrap()=value.clone();
   assert!(parse_value(&input).is_err(),"accepted {path}: {value}");
 }
 eprintln!("20 exact-contract rejection cases");
}
#[test]
fn dependency_digest_and_refusal(){
 let mut a=manifest(Profile::VerifiedMatch);
 let mut b=a["packages"][0].clone();
 b["id"]=json!("example.dependency"); b["skill"]["id"]=json!("example.dependency-skill");
 a["packages"].as_array_mut().unwrap().push(b);
 a["packages"][0]["dependencies"]=json!([{"id":"example.dependency","version":1}]);
 let baseline=parse_value(&a).unwrap();
 let baseline_digest=baseline["example.package"].digest().unwrap();
 let mut changed=a.clone();
 changed["packages"][1]["provenance"]["source_revision"]=json!("b".repeat(40));
 assert_ne!(parse_value(&changed).unwrap()["example.package"].digest().unwrap(),baseline_digest);
 let mut absent=a.clone();absent["packages"].as_array_mut().unwrap().pop();
 assert!(parse_value(&absent).is_err());
 let mut version=a.clone();version["packages"][0]["dependencies"][0]["version"]=json!(2);
 assert!(parse_value(&version).is_err());
 let mut cycle=a.clone();cycle["packages"][1]["dependencies"]=json!([{"id":"example.package","version":1}]);
 assert!(parse_value(&cycle).is_err());
 let mut duplicate=a.clone();duplicate["packages"][1]["skill"]["id"]=json!("example.verify");
 assert!(parse_value(&duplicate).is_err());
}
#[test]
fn no_revoked_or_incompatible_reuse_status(){
 let expected=good(Profile::VerifiedMatch);
 let actual=expected.digest().unwrap();
 for (recorded,compatible,digest,want) in [
      (State::Admitted,true,actual.as_str(),State::Admitted),
      (State::Admitted,false,actual.as_str(),State::Stale),
      (State::Admitted,true,"different",State::Incompatible),
      (State::Revoked,true,"different",State::Revoked),
      (State::Revoked,false,actual.as_str(),State::Revoked),
      (State::Rejected,true,actual.as_str(),State::Rejected)
 ]{
     let entry=Entry{state:recorded,proposal:crate::audit::Proposal{contract_sha256:digest.to_string()},compatible};
     assert_eq!(state(&entry,&expected).unwrap(),want);
 }
}
#[test]
fn mismatching_negative_control_refuses(){
 let mut negative=None;
 let resolved=good(Profile::VerifiedMatchWithNegativeControl);
 crate::flow::BAD_NEGATIVE.with(|b|b.set(true));
 let result=select_effect(Some(&resolved),current_binding().unwrap().1,"synthetic-run",&mut negative);
 assert!(result.is_err());
 assert!(negative.is_none());
}
#[test]
fn print_binding_identity(){
 let resolved=good(Profile::VerifiedMatchWithNegativeControl);
 eprintln!("SDK_EFFECT_KEY={} SDK_RUNTIME_KEY={} SDK_RESOLVED_DIGEST={}", Resolved::implementation(),runtime_key().unwrap(),resolved.digest().unwrap());
}
#[test]
fn approval_binding_probe(){
  let current=good(Profile::VerifiedMatchWithNegativeControl);
  let current_runtime=runtime_key().unwrap();
  let current_digest=current.digest().unwrap();
  if let Ok(path)=std::env::var("AUDIT_RECORD_WRITE"){
      let record=json!({"contract":current,"runtime_key":current_runtime,"digest":current_digest});
      std::fs::write(path,serde_json::to_vec(&record).unwrap()).unwrap();
      return;
  }
  if let Ok(path)=std::env::var("AUDIT_RECORD_READ"){
      let prior:Value=serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
      let same_runtime=prior["runtime_key"]==current_runtime;
      let same_digest=prior["digest"]==current_digest;
      let is_current=Resolved::is_current(&prior["contract"]).unwrap();
      let entry=Entry{state:State::Admitted,proposal:crate::audit::Proposal{
          contract_sha256:prior["digest"].as_str().unwrap().to_string()},compatible:is_current&&same_runtime};
      let status=state(&entry,&current).unwrap();
      eprintln!("same_runtime={same_runtime} same_digest={same_digest} is_current={is_current} reuse_state={status:?}");
      if std::env::var("AUDIT_EXPECT").as_deref()==Ok("same"){
          assert!(same_runtime && same_digest && is_current);
          assert_eq!(status,State::Admitted);
      }else{
          assert!(!same_runtime && !same_digest && !is_current);
          assert_eq!(status,State::Incompatible);
      }
  }
}
