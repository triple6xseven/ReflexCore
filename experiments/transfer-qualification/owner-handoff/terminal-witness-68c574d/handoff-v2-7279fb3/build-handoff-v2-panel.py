"""Create matched Rust host binaries from PRIOR qualified original.rs, new production inspection.rs, and output bin directory. Scripted model, POSIX file identities; hook-only production extraction. See HANDOFF-V2-PANEL.md."""
from pathlib import Path
import sys, hashlib
original,source,out=map(Path,sys.argv[1:4])
a=original.read_text()
def sub(s,old,new):
    assert s.count(old)==1, (old,s.count(old))
    return s.replace(old,new)
header=r'''
use std::sync::atomic::{AtomicUsize,AtomicBool, Ordering};
static DECISION: AtomicUsize=AtomicUsize::new(0);
static STOP: AtomicBool=AtomicBool::new(false);
static FINAL_SNAPSHOT:AtomicBool=AtomicBool::new(false);
fn stop()->bool {STOP.load(Ordering::SeqCst)}
fn fi_hook(kind:&str){
    let idx=if kind=="enter" {DECISION.fetch_add(1,Ordering::SeqCst)+1} else {DECISION.load(Ordering::SeqCst)};
    let key=format!("{kind}:{idx}");
    if kind=="final_check" {FINAL_SNAPSHOT.store(true,Ordering::SeqCst);}
    if std::env::var("STOP_AT").unwrap_or_default()==key {STOP.store(true,Ordering::SeqCst);}
    if kind=="refresh" {
        if std::env::var("MUTATE").unwrap_or_default().split(',').any(|i|i==idx.to_string()) {
            let path=PathBuf::from(std::env::var("FIXTURE").unwrap()).join("b.bin");
            // Rename rather than in-place overwrite to force observable identity change even with coarse timestamps.
            let temp=path.with_extension("swap");
            fs::write(&temp, if idx%2==1{b"second".as_slice()}else{b"third!"}).unwrap();
            fs::rename(&temp,&path).unwrap();
        }
    }
    eprintln!("HOOK:{key}");
}
'''
a=header+a
a=sub(a,'{Ok(Self{calls:0,scenario:','{eprintln!("SESSION"); if std::env::var("UNAVAILABLE").unwrap_or_default()=="1" {return Err("no model session".into())} Ok(Self{calls:0,scenario:')
a=sub(a,'    session.calls+=1;', '    session.calls+=1; eprintln!("MODEL_CALL");')
start=a.index('    let choice=if session.scenario'); end=a.index('    Ok((serde_json::from_value',start)
a=a[:start]+'''    let preferred=std::env::var("PREFERRED").unwrap_or_default();
    let choice=if std::env::var("BAD_CHOICE").ok().as_deref()==Some("1") {"undeclared_tool"} else if choices.iter().any(|c|c.as_str()==Some(preferred.as_str())) {preferred.as_str()} else {choices[0].as_str().unwrap()};
'''+a[end:]
a=sub(a,'    if cancelled(){return Err("cancelled".into())}', '    fi_hook("model_submit"); if cancelled(){return Err("cancelled".into())}')
a=sub(a,'    Ok((serde_json::from_value(json!({"next":choice}))?,RequestMetrics', '    fi_hook("model_reply"); if cancelled(){return Err("cancelled".into())} Ok((serde_json::from_value(json!({"next":choice}))?,RequestMetrics')
a=sub(a,'        for index in indices {\n            if cancelled()', '        for index in indices {\n            fi_hook("byte_verify");\n            if cancelled()')
a=sub(a,'    if draft_inventory(root, boundary)? != files {\n        return Err("inventory changed during folder inspection".into());', '    fi_hook("post_observe");\n    if draft_inventory(root, boundary)? != files {\n        return Err("inventory changed during folder inspection".into());')
start=a.index('    let goal=if scenario==');end=a.index('    let root=Directory',start)
a=a[:start]+'''    let goal=std::env::var("BRIEF")?;
'''+a[end:]
a=sub(a,'Instant::now()+Duration::from_secs(5),||false','Instant::now()+Duration::from_secs(5),stop')
start=a.index('fn run(\n')
prefix=a[:start];run=a[start:]
run=sub(run,'        if pending.is_empty() {\n            break;\n        }','        if pending.is_empty() {\n            break;\n        }\n        fi_hook("enter");')
run=sub(run,'        requests.push(metrics);','        requests.push(metrics);\n        fi_hook("selected");')
run=sub(run,'        let fresh = draft_inventory','        fi_hook("refresh");\n        let fresh = draft_inventory')
run=sub(run,'        let result = inspect(', '        fi_hook("inspect");\n        let result = inspect(')
run=sub(run,'    if cancelled() {\n        return Err("folder inspection stopped".into());\n    }\n    if draft_inventory','    fi_hook("final_check");\n    if cancelled() {\n        return Err("folder inspection stopped".into());\n    }\n    if draft_inventory')
# Trigger at the last successful inventory observation, BEFORE it returns, not after publication.
prefix=sub(prefix,'    Ok(files)\n}', '    if FINAL_SNAPSHOT.load(Ordering::SeqCst){fi_hook("final_inventory_return");}\n    Ok(files)\n}')
out.mkdir(parents=True,exist_ok=True)
(out/'baseline.rs').write_text(prefix+run)

body=source.read_text()
a=prefix+run
prefix=a[:a.index('const MAX_DECISIONS:')]
main=a[a.index('fn main() -> AgentResult<()>'):]
# Fixed identity of the *scripted fixture*, not an installed or contacted model.
synthetic_digest=hashlib.sha256(b'reflex-handoff-qualification/scripted-fixture-v1').hexdigest()
prefix=prefix.replace('struct RequestMetrics{eligible_count:usize,selected:String}',"struct RequestMetrics{eligible_count:usize,selected:String,model_digest:&'static str}")
prefix=prefix.replace('RequestMetrics{eligible_count:choices.len(),selected:choice.into()}',f'RequestMetrics{{eligible_count:choices.len(),selected:choice.into(),model_digest:"{synthetic_digest}"}}')
assert prefix.count(synthetic_digest)==1

def cut(start,end):
    return body[body.index(start):body.index(end,body.index(start))]
def probe(text,before,after):
    assert text.count(before)==1,(before,text.count(before))
    return text.replace(before,after)
semantic=cut('const MAX_DECISIONS:', '#[derive(Deserialize)]\n#[serde(deny_unknown_fields)]\nstruct Preview')
semantic=probe(semantic,'                if until_check < count {','                if until_check < count {\n                    fi_hook("byte_verify");')
semantic=probe(semantic,'    if draft_inventory(root, boundary)? != files {','    fi_hook("post_observe");\n    if draft_inventory(root, boundary)? != files {')
loop=cut('pub(super) fn run(', '#[cfg(test)]').replace('pub(super) fn run','fn run')
loop=probe(loop,'        check()?;\n        // A superseded','        fi_hook("enter");\n        check()?;\n        // A superseded')
loop=probe(loop,'        };\n        check()?;\n        let fresh','        };\n        fi_hook("selected");\n        check()?;\n        fi_hook("refresh");\n        let fresh')
loop=probe(loop,'        let result = inspect(', '        fi_hook("inspect");\n        let result = inspect(')
loop=probe(loop,'    check()?;\n    if draft_inventory','    fi_hook("final_check");\n    check()?;\n    if draft_inventory')
loop=probe(loop,'    check()?;\n    println!("{payload}");','    fi_hook("before_publication");\n    check()?;\n    println!("{payload}");')
(out/"shipping.rs").write_text(prefix+semantic+loop+main)
print('inspection sha256:',hashlib.sha256(source.read_bytes()).hexdigest())
