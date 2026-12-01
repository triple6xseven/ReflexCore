use super::campaign::{Ledger, Units, CEILING};
use super::owned::{check, headroom};
use crate::uia_actions::session;
use sha2::{Digest, Sha256};
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::os::windows::{fs::OpenOptionsExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MIB: usize = 1024 * 1024;
const RECIPE: &[(&str, &[u8])] = &[
    ("checkpoint.py",include_bytes!("../../tasks/neural_lab/repair/checkpoint.py")),
    (
        "fit.py",
        include_bytes!("../../tasks/neural_lab/repair/fit.py"),
    ),
    (
        "contract.py",
        include_bytes!("../../tasks/neural_lab/repair/contract.py"),
    ),
    (
        "policy.txt",
        include_bytes!("../../tasks/neural_lab/repair/policy.txt"),
    ),
    (
        "families.tsv",
        include_bytes!("../../tasks/neural_lab/repair/families.tsv"),
    ),
];

pub(crate) fn run(mode: &str) -> Result<()> {
    let (bucket, seconds, updates, microbatches) = match mode {
        "sanity-v3" => ("sanity", 300, 24, 24),
        "diagnostic" => ("fit_diagnostic", 168, 4, 4),
        "a" => ("fit_a", 900, 16, 16),
        "export" => ("export_agreement",45,0,0),
        "reference" => ("export_agreement",120,0,0),
        _ => return Err("unsupported training recipe".into()),
    };
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("runtime root unavailable")?)
        .join("ReflexNeuralLab");
    let sanity = mode == "sanity-v3";
    let stop = root.join(if sanity { "intent-repair-v3" } else { "intent-repair-v2" }).join("STOP");
    let deadline = Instant::now() + Duration::from_secs(seconds as u64);
    check(deadline, &stop)?;
    let memory = headroom()?;
    // Previous measured BF16 Smol process private footprint was ~958 MB.
    // Reuse the published conservative 1024 MiB working envelope and floors.
    let ram_min = (768 + match mode {"a"|"reference"|"sanity-v3"=>1280,"export"=>256,_=>1024}) * MIB;
    let commit_min = (1024 + 1024) * MIB;
    if memory.available < ram_min || memory.commit < commit_min {
        return Err(format!(
            "cold fit deferred: available={} required={} commit_headroom={} required={}",
            memory.available, ram_min, memory.commit, commit_min
        )
        .into());
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tasks/neural_lab/repair");
    let mut recipe = Sha256::new();
    recipe.update(b"smol:12fd25f:cpu-bf16:rank8:last-down:adamw:seed1731:v2");
    recipe.update(if matches!(mode,"export"|"reference") {b"a"} else {mode.as_bytes()});
    let mut pins = Vec::new();
    for &(name, expected) in RECIPE {
        let mut file = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(dir.join(name))?;
        let mut bytes = Vec::new();
        (&mut file)
            .take((expected.len() + 1) as u64)
            .read_to_end(&mut bytes)?;
        if bytes != expected {
            return Err("training source changed since build".into());
        }
        recipe.update(expected);
        pins.push(file);
    }
    let recipe = format!("{:x}", recipe.finalize());
    let fit_recipe=recipe.clone();
    let script=match mode {"export"=>"export.py","reference"=>"reference.py","sanity-v3"=>"sanity.py",_=>"fit.py"};
    let recipe=if matches!(mode,"export"|"reference"|"sanity-v3") {
        let expected:&[u8]=match mode {
            "reference"=>include_bytes!("../../tasks/neural_lab/repair/reference.py"),
            "sanity-v3"=>include_bytes!("../../tasks/neural_lab/repair/sanity.py"),
            _=>include_bytes!("../../tasks/neural_lab/repair/export.py")
        };
        let mut file=OpenOptions::new().read(true).share_mode(1).open(dir.join(script))?;
        let mut content=Vec::new();
        (&mut file).take((expected.len()+1) as u64).read_to_end(&mut content)?;
        if content!=expected {return Err("export source changed".into())}
        pins.push(file);
        format!("{:x}",Sha256::digest([fit_recipe.as_bytes(),expected].concat()))
    }else{recipe};
    let profile = format!(
        "{:x}",
        Sha256::digest(b"smol:12fd25f77366fa6b3b4b768ec3050bf629380bac:cpu:bfloat16:2:256:v2")
    );
    let amount = Units {
        seconds,
        generations: match mode { "reference"=>6, "sanity-v3"=>12, _=>0 },
        updates,
        microbatches,
    };
    let owner=session::contain_model_supervisor()?;
    let mut ledger = Ledger::host()?;
    let id = if sanity { ledger.reserve_followup_sanity(&owner, &profile, &recipe, amount)? }
        else { ledger.reserve(Some(&owner),bucket, &profile, &recipe, amount, CEILING)? };
    let started = Instant::now();
    let mut child = Command::new(root.join("venv/Scripts/python.exe"))
        .args(["-I", "-B", "-X", "utf8"])
        .arg(dir.join(script))
        .arg(mode)
        .env("HF_HUB_OFFLINE", "1")
        .env("TRANSFORMERS_OFFLINE", "1")
        .env("CUDA_VISIBLE_DEVICES", "")
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::piped())
        .spawn()?;
    let job = session::contain(&child)?;
    let mut input = child.stdin.take().ok_or("worker stdin unavailable")?;
    let packet = serde_json::json!({"schema":"reflex.managed.fit.v2","recipe":recipe,"mode":mode,"fit_recipe":fit_recipe,"ledger_attempt":id});
    writeln!(input, "{packet}")?;
    drop(input);
    let (status,minimum,job_accounting)=super::owned::wait(&mut child,&job,deadline,&stop,memory,headroom)?;
    println!("{}",serde_json::json!({"ledger_attempt":id,"job":job_accounting,"headroom_initial_bytes":memory,"headroom_minimum_bytes":minimum,"wall_ms":started.elapsed().as_millis(),"charged_generations":amount.generations,"charged_updates":amount.updates,"charged_microbatches":amount.microbatches,"charged_forward_evaluations":if sanity{12}else{0}}));
    // A worker interruption can occur between a real optimizer step and its
    // checkpoint. Charge the upper bound; recovery cannot refund that step.
    let measured = started.elapsed().as_millis().div_ceil(1000).try_into()?;
    ledger.finish(
        id,
        Units {
            seconds: measured,
            ..amount
        },
    )?;
    if !status?.success() {
        return Err("fit worker failed".into());
    }
    Ok(())
}
