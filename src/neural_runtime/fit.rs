use super::campaign::{Ledger, Units, CEILING};
use super::llama::{check, headroom};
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
        "diagnostic" => ("fit_diagnostic", 168, 4, 4),
        "a" => ("fit_a", 900, 16, 16),
        _ => return Err("unsupported training recipe".into()),
    };
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("runtime root unavailable")?)
        .join("ReflexNeuralLab");
    let stop = root.join("intent-repair-v2").join("STOP");
    let deadline = Instant::now() + Duration::from_secs(seconds as u64);
    check(deadline, &stop)?;
    let memory = headroom()?;
    // Previous measured BF16 Smol process private footprint was ~958 MB.
    // Reuse the published conservative 1024 MiB working envelope and floors.
    let ram_min = (768 + if mode == "a" { 1280 } else { 1024 }) * MIB;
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
    recipe.update(mode.as_bytes());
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
    let profile = format!(
        "{:x}",
        Sha256::digest(b"smol:12fd25f77366fa6b3b4b768ec3050bf629380bac:cpu:bfloat16:2:256:v2")
    );
    let amount = Units {
        seconds,
        generations: 0,
        updates,
        microbatches,
    };
    session::contain_model_supervisor()?;
    let mut ledger = Ledger::host()?;
    let id = ledger.reserve(bucket, &profile, &recipe, amount, CEILING)?;
    let started = Instant::now();
    let mut child = Command::new(root.join("venv/Scripts/python.exe"))
        .args(["-I", "-B", "-X", "utf8"])
        .arg(dir.join("fit.py"))
        .arg(mode)
        .env("HF_HUB_OFFLINE", "1")
        .env("TRANSFORMERS_OFFLINE", "1")
        .env("CUDA_VISIBLE_DEVICES", "")
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::piped())
        .spawn()?;
    let job = session::contain(&child)?;
    let mut input = child.stdin.take().ok_or("worker stdin unavailable")?;
    let packet = serde_json::json!({"schema":"reflex.managed.fit.v2","recipe":recipe,"mode":mode});
    writeln!(input, "{packet}")?;
    drop(input);
    let status: Result<_> = (|| loop {
        check(deadline, &stop)?;
        let sampled = headroom()?;
        if sampled.available < 768 * MIB || sampled.commit < 1024 * MIB {
            return Err(format!("fit pressure floor: available={} commit_headroom={}",sampled.available,sampled.commit).into());
        }
        if let Some(exit) = child.try_wait()? {
            break Ok(exit);
        }
        std::thread::sleep(Duration::from_millis(25));
    })();
    drop(job);
    child.wait()?;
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
