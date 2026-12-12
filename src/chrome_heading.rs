mod browser;

use crate::Result;
use serde::Deserialize;
use std::fs::OpenOptions;
use std::io::{self, Read, Write};

const SCHEMA: &str = "reflexcore.chrome.heading.v1";
const LIMIT: usize = 1024;
const PIPE_PREFIX: &str = r"\\.\pipe\ReflexCore.Chrome.Heading.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    operation: String,
    code: String,
    outcome: Option<String>,
}

pub(crate) fn read_frame(reader: &mut impl Read) -> Result<Vec<u8>> {
    let mut length = [0; 4];
    reader.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if !(1..=LIMIT).contains(&length) {
        return Err("Invalid Chrome frame length".into());
    }
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn write_frame(writer: &mut impl Write, bytes: &[u8]) -> Result<()> {
    if !(1..=LIMIT).contains(&bytes.len()) {
        return Err("Invalid Chrome frame length".into());
    }
    writer.write_all(&(bytes.len() as u32).to_le_bytes())?;
    writer.write_all(bytes)?;
    writer.flush()?;
    Ok(())
}

fn valid_code(code: &str) -> bool {
    code.len() == 32
        && code
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) fn run(args: &[String]) -> Result<()> {
    let id = args[0]
        .strip_prefix("chrome-extension://")
        .and_then(|origin| origin.strip_suffix('/'))
        .ok_or("Invalid Chrome extension origin")?;
    if id.len() != 32
        || !id.bytes().all(|byte| (b'a'..=b'p').contains(&byte))
        || args.len() > 2
        || args.get(1).is_some_and(|arg| {
            arg.strip_prefix("--parent-window=")
                .is_none_or(|window| window.parse::<u64>().is_err())
        })
    {
        return Err("Invalid Chrome native host launch".into());
    }

    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let claim = read_frame(&mut input)?;
    if serde_json::from_slice::<serde_json::Value>(&claim).ok()
        .and_then(|value| value.get("schema").cloned())
        .is_some_and(|schema| schema == "reflexcore.watch.v1")
    {
        return crate::browser_media::watch_page(id, &claim, &mut input, &mut output);
    }
    let Ok(first) = serde_json::from_slice::<Request>(&claim) else {
        // The browser protocol has a distinct schema and pipe. A heading
        // claim cannot be used to authorize a window observation.
        return browser::run(id, &claim, &mut input, &mut output);
    };
    if first.operation != "claim" || !valid_code(&first.code) || first.outcome.is_some() {
        return Err("Expected one explicit Chrome heading pairing code".into());
    }
    let mut studio = match OpenOptions::new()
        .read(true)
        .write(true)
        .open(format!("{PIPE_PREFIX}{}", first.code))
    {
        Ok(pipe) => pipe,
        Err(_) => {
            return write_frame(
                &mut output,
                &serde_json::to_vec(&serde_json::json!({
                    "schema": SCHEMA, "error": "The Studio task is unavailable or expired."
                }))?,
            );
        }
    };
    write_frame(&mut studio, &claim)?;
    write_frame(&mut output, &read_frame(&mut studio)?)?;
    for _ in 0..2 {
        let frame = read_frame(&mut input)?;
        let request: Request = serde_json::from_slice(&frame)?;
        if request.code != first.code {
            return Err("Chrome heading pairing changed".into());
        }
        match (request.operation.as_str(), request.outcome.as_deref()) {
            ("authorize", None) => {}
            (
                "complete",
                Some("highlighted" | "not_found" | "ambiguous" | "unconfirmed" | "stopped"),
            ) => {}
            _ => return Err("Unsupported Chrome heading operation".into()),
        }
        write_frame(&mut studio, &frame)?;
        write_frame(&mut output, &read_frame(&mut studio)?)?;
        if request.operation == "complete" {
            return Ok(());
        }
    }
    Err("Chrome task closed without a terminal result".into())
}
