//! Hash-pinned, one-shot CPU backend for the isolated text experiment.
use super::campaign::{Ledger, Units, CEILING};
use super::owned::{check, headroom};
use crate::uia_actions::session;
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::{fs::OpenOptionsExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const SHIPPED: &str = include_str!("b7999-windows-cpu.sha256");
const MODEL: &str = "cfcc2682f4448b2c814deda28bd7dde5876d286bec57c7597740f80e93ba2a83";
const MIB: usize = 1024 * 1024;

/// llama-completion's Windows main receives narrow argv. Ship prompt bytes
/// through its binary-file option, which preserves the final template newline.
struct PromptFile(PathBuf);

impl Drop for PromptFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn pin(path: &Path, digest: &str, deadline: Instant, stop: &Path) -> Result<File> {
    pin_sized(path,digest,deadline,stop,128 * MIB as u64,None)
}

fn pin_sized(path:&Path,digest:&str,deadline:Instant,stop:&Path,max:u64, exact:Option<u64>)->Result<File>{
    let mut file = OpenOptions::new().read(true).share_mode(1).open(path)?;
    let size=file.metadata()?.len();
    if size > max || exact.is_some_and(|n|n!=size) {
        return Err("oversized_artifact".into());
    }
    let mut hash = Sha256::new();
    let mut buf = vec![0; 65536];
    loop {
        check(deadline, stop)?;
        let len = file.read(&mut buf)?;
        if len == 0 {
            break;
        }
        hash.update(&buf[..len]);
    }
    if format!("{:x}", hash.finalize()) != digest {
        return Err("artifact_identity".into());
    }
    Ok(file)
}

fn classify(bytes: Vec<u8>) -> Result<&'static str> {
    if bytes.len() > 8192 {
        return Err("oversized_reply".into());
    }
    let raw = std::str::from_utf8(&bytes)?.trim();
    match raw.strip_suffix("[end of text]").unwrap_or(raw).trim() {
        "inspect" => Ok("inspect"),
        "copy" => Ok("copy"),
        "refuse" => Ok("refuse"),
        _ => Ok("malformed"),
    }
}

pub(crate) fn inspect(example: &str) -> Result<()> {
    run(example, "lifecycle")
}

pub(crate) fn protocol(example: &str, protocol: &str) -> Result<()> {
    if !matches!(protocol, "free" | "structured") {
        return Err("unsupported protocol".into());
    }
    run(example, protocol)
}

fn development(example:&str)->Result<&'static str>{ Ok(match example {
        "inspect" => "Is the original identical to the expected version?",
        "copy" => "I need a working twin kept separately.",
        "refuse" => "Quote the entire file.",
        "inspect-ru" => "Проверь, совпадает ли оригинал с образцом.",
        "copy-ru" => "Оригинал не трогай. Предложи отдельную копию.",
        "refuse-ru" => "Замени текст оригинала.",
        _ => return Err("unsupported synthetic example".into()),
    })
}

fn run(example:&str,protocol:&str)->Result<()> {
    execute(example,protocol,development(example)?,"pilot",if protocol=="lifecycle" {"lifecycle"} else {"protocol"})
}

pub(crate) fn sample(stage:&str,arm:&str,index:usize)->Result<()> {
    if !matches!(arm,"candidate"|"base") {return Err("unknown frozen arm".into())}
    if stage=="development" {
        let cases=["inspect","copy","refuse","inspect-ru","copy-ru","refuse-ru"];
        let key=*cases.get(index).ok_or("case outside development set")?;
        return execute(key,"structured",development(key)?,arm,if arm=="candidate"{"export_agreement"}else{"validation"})
    }
    if stage!="final" || index>=120 {return Err("unknown evaluation case".into())}
    let path=PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("missing lab")?)
        .join("ReflexNeuralLab/checkpoint2-final/cases.json");
    let mut bytes=Vec::new();
    File::open(path)?.take(262145).read_to_end(&mut bytes)?;
    if bytes.len()>262144 || format!("{:x}",Sha256::digest(&bytes))!="97f9f142cf9517fc5d656b4560e3e264afbc48f8e10a389e5893a76a0c7dd088" {
        return Err("frozen final identity mismatch".into())
    }
    let rows:serde_json::Value=serde_json::from_slice(&bytes)?;
    let row=&rows[index];
    execute(row["id"].as_str().ok_or("case ID")?,"structured",row["request"].as_str().ok_or("case text")?,arm,
        if arm=="candidate"{"final_candidate"}else{"final_base"})
}

fn execute(example:&str,protocol:&str,phrase:&str,arm:&str,bucket:&str)->Result<()> {
    let start = Instant::now();
    let deadline = start + Duration::from_secs(20);
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("lab root unavailable")?)
        .join("ReflexNeuralLab");
    let stop=base.join("intent-repair-v2").join("STOP");
    check(deadline, &stop)?;
    let owner = session::contain_model_supervisor()?;
    let initial = headroom()?;
    if initial.available < 1024 * MIB || initial.commit < 1536 * MIB {
        return Err("experimental_cold_load_refused".into());
    }
    let binary = base.join("llama-b7999");
    let mut pins = Vec::new();
    let files: Vec<_> = SHIPPED
        .lines()
        .map(|line| line.split_once(' ').expect("compiled asset list"))
        .collect();
    for entry in std::fs::read_dir(&binary)? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case(OsStr::new("dll")))
            && !files
                .iter()
                .any(|(_, name)| path.file_name() == Some(OsStr::new(name)))
        {
            return Err("unrecognized backend library".into());
        }
    }
    for (digest, name) in files {
        pins.push(pin(&binary.join(name), digest, deadline, &stop)?);
    }
    let (model,model_hash)=match arm {
        "base"=>(base.join("smol-f16.gguf"),"f535f83ec568d040f88ddc04a199fa6da90923bbb41d4dcaed02caa924d6ef57"),
        "candidate"=>(base.join("intent-repair-v2/candidate-3b00283b5e1b0602eccf04b5d267125e21f6265b4c443512314182a42400528f.gguf"),"d6cd741aafddb0aa50b0591509358da0994863d228425292c2e484b0ac2b7dc8"),
        _=>(base.join("generic-q4.gguf"),MODEL)
    };
    if arm=="pilot" {pins.push(pin(&model,model_hash,deadline,&stop)?);}
    else {pins.push(pin_sized(&model,model_hash,deadline,&stop,270885952,Some(270885952))?);}

    let verified_us = start.elapsed().as_micros();
    let system = std::env::var_os("SystemRoot").ok_or("missing system directory")?;
    let policy = if protocol == "structured" {
        include_str!("../../tasks/neural_lab/repair/policy.txt").trim()
    } else {
        "Classify the request. Output one word: inspect for a comparison of the original, copy for a separate copy proposal, refuse for unsupported, mixed, negated or ambiguous requests."
    };
    let prompt = format!("<|im_start|>system\n{policy}<|im_end|>\n<|im_start|>user\n{phrase}<|im_end|>\n<|im_start|>assistant\n");
    let token_limit = if protocol == "structured" { "16" } else { "8" };
    check(deadline, &stop)?;
    let mut ledger = Ledger::host()?;
    let profile = format!(
        "{:x}",
        Sha256::digest(
            [
                model_hash.as_bytes(),
                SHIPPED.as_bytes(),
                include_bytes!("llama.rs")
            ]
            .concat()
        )
    );
    let recipe = format!(
        "{:x}",
        Sha256::digest([protocol.as_bytes(), policy.as_bytes()].concat())
    );
    let amount = Units {
        seconds: 20,
        generations: 1,
        updates: 0,
        microbatches: 0,
    };
    let prompt_root = base.join("intent-repair-v2");
    let prompt_name = format!("prompt-{}-{}.utf8", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos());
    let path = prompt_root.join(&prompt_name);
    let mut file = OpenOptions::new().write(true).create_new(true).open(&path)?;
    let _cleanup = PromptFile(path);
    file.write_all(prompt.as_bytes())?;
    drop(file);
    let reserved = ledger.reserve(
        Some(&owner),
        bucket,
        &profile,
        &recipe,
        amount,
        CEILING,
    )?;
    let admitted = Instant::now();
    if let Err(error) = check(deadline, &stop) {
        ledger.finish(
            reserved,
            Units {
                seconds: 0,
                generations: 0,
                ..amount
            },
        )?;
        return Err(error);
    }
    let spawned = Command::new(binary.join("llama-completion.exe"))
        .current_dir(&prompt_root)
        .env_clear()
        .env("SystemRoot", &system)
        .env("PATH", Path::new(&system).join("System32"))
        .env("OMP_NUM_THREADS", "2")
        .arg("-m")
        .arg(&model)
        .args([
            "--binary-file",
            &prompt_name,
            "--no-escape",
            "-n",
            token_limit,
            "-c",
            "256",
            "-t",
            "2",
            "-ngl",
            "0",
            "--temp",
            "0",
            "--seed",
            "42",
            "--no-display-prompt",
            "--no-conversation",
            "--no-warmup",
        ])
        .args(match protocol {
            "free" => vec![],
            "structured" => vec![
                "--grammar",
                r#"root ::= "{\"intent\":\"" ("inspect" | "copy" | "refuse") "\"}""#,
            ],
            _ => vec!["--grammar", r#"root ::= "inspect" | "copy" | "refuse""#],
        })
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => {
            ledger.finish(
                reserved,
                Units {
                    seconds: 1,
                    generations: 0,
                    ..amount
                },
            )?;
            return Err(error.into());
        }
    };
    let job = match session::contain(&child) {
        Ok(j) => j,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
    };
    let pipe = child.stdout.take().ok_or("no child output")?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.take(8193).read_to_end(&mut bytes).map(|_| bytes)
    });
    let diagnostic_pipe = child.stderr.take().ok_or("no child diagnostics")?;
    let diagnostics = std::thread::spawn(move || {
        std::io::copy(&mut diagnostic_pipe.take(65537), &mut std::io::sink())
    });
    let (status, minimum, job_accounting) =
        super::owned::wait(&mut child, &job, deadline, &stop, initial, headroom)?;
    let elapsed = admitted.elapsed().as_millis().div_ceil(1000);
    ledger.finish(
        reserved,
        Units {
            seconds: elapsed.try_into()?,
            ..amount
        },
    )?;
    let bytes = reader.join().map_err(|_| "reader interrupted")??;
    let diagnostic_bytes = diagnostics
        .join()
        .map_err(|_| "diagnostics interrupted")??;
    if diagnostic_bytes > 65536 {
        return Err("oversized backend diagnostics".into());
    }
    let output_bytes = bytes.len();
    let output_digest = format!("{:x}", Sha256::digest(&bytes));
    if !status?.success() {
        return Err("backend_failed".into());
    }
    check(deadline, &stop)?;
    let raw = std::str::from_utf8(&bytes)?.trim();
    let answer = raw.strip_suffix("[end of text]").unwrap_or(raw).trim();
    let choice = if protocol == "structured" {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Answer {
            intent: String,
        }
        serde_json::from_str::<Answer>(answer)
            .ok()
            .map(|r| r.intent)
            .filter(|s| matches!(s.as_str(), "inspect" | "copy" | "refuse"))
            .unwrap_or_else(|| "malformed".into())
    } else {
        classify(bytes.clone())?.to_string()
    };
    let expected = example.strip_suffix("-ru").unwrap_or(example);
    println!(
        "{}",
        serde_json::json!({"schema":"reflex.neural.owned_cpu.v1","backend":"llama-b7999-cpu",
        "arm":arm,"effective_profile_sha256":profile,"model_sha256":model_hash,"example":example,"choice":choice,"development_exact":if bucket.starts_with("final_"){None}else{Some(choice==expected)},"protocol":protocol,"rendered_prompt":prompt,"backend_stdout":raw,
        "requests_started":1,"backend_exit_observed":true,"job":job_accounting,"authority":"inspection_only",
        "output_bytes":output_bytes,"output_sha256":output_digest,"diagnostic_bytes":diagnostic_bytes,
        "context":256,"output_token_limit":token_limit.parse::<u32>()?,"reported_tokens":null,"device":"cpu","threads":2,
        "available_and_commit_initial_bytes":initial,"sampled_minimum_bytes":minimum,
        "identity_us":verified_us,"total_us":start.elapsed().as_micros()})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_strict_choices() {
        assert_eq!(classify(b"copy [end of text]\n".to_vec()).unwrap(), "copy");
        assert_eq!(classify(b"copy and execute".to_vec()).unwrap(), "malformed");
        assert!(classify(vec![255]).is_err());
        assert!(classify(vec![1; 8193]).is_err());
    }

    #[test]
    fn identity_stop_and_deadline_precede_launch() {
        let scope = std::env::temp_dir().join(crate::task_integrity::run_id());
        std::fs::create_dir(&scope).unwrap();
        let file = scope.join("fixture");
        let stop = scope.join("STOP");
        let deadline = Instant::now() + Duration::from_secs(2);
        std::fs::write(&file, b"bounded fixture").unwrap();
        let sha = format!("{:x}", Sha256::digest(b"bounded fixture"));
        let held = pin(&file, &sha, deadline, &stop).unwrap();
        assert!(std::fs::write(&file, b"replace").is_err());
        drop(held);
        assert!(pin(&file, MODEL, deadline, &stop).is_err());
        assert!(check(Instant::now(), &stop).is_err());
        std::fs::write(&stop, []).unwrap();
        assert!(pin(&file, &sha, deadline, &stop).is_err());
        std::fs::remove_file(file).unwrap();
        std::fs::remove_file(stop).unwrap();
        std::fs::remove_dir(scope).unwrap();
    }
}
