
use std::{path::Path, fs, io::Read};
use sha2::{Sha256, Digest};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Inputs = std::collections::BTreeMap<String,String>;
const COMMON: &[&str] = &[];
pub static PROBES: AtomicUsize = AtomicUsize::new(0);
fn metadata(path: &Path) -> std::io::Result<fs::Metadata> {
    PROBES.fetch_add(1,Relaxed);
    fs::symlink_metadata(path)
}
fn scope_paths(_: &str) -> Result<Vec<String>> {Ok(vec![])}
fn git(args: &[&str]) -> Result<Vec<u8>> {
    // Deterministic generated index witness; not real Git or Windows behavior.
    let mut bytes=Vec::new();
    for arg in args {bytes.extend_from_slice(arg.as_bytes());bytes.push(0);}
    Ok(bytes)
}
fn field(h: &mut Sha256, bytes: &[u8]) {
    h.update((bytes.len() as u64).to_le_bytes());
    h.update(bytes);
}
fn observation_names<'a>(
    paths: impl IntoIterator<Item = &'a str>,
) -> std::collections::BTreeSet<String> {
    let mut names = std::collections::BTreeSet::new();
    let mut parents = std::collections::HashSet::new();
    for name in paths {
        names.insert(name.to_owned());
        for parent in Path::new(name).ancestors().skip(1) {
            let spelling = parent.as_os_str();
            if parents.contains(spelling) {
                continue;
            }
            // Bound the memo even when every input has a different parent.
            // Each uncached parent still produces the same names below.
            if parents.len() < 64 {
                parents.insert(spelling);
            }
            for instruction in ["AGENTS.md", "AGENTS.override.md"] {
                names.insert(
                    parent
                        .join(instruction)
                        .to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                );
            }
        }
    }
    names
}

pub fn revision(
    root: &Path,
    files: &[&str],
    scope: &str,
    extra: &[String],
) -> Result<(String, Inputs)> {
    let mut inputs = Inputs::new();
    let dynamic = scope_paths(scope)?;
    let names = observation_names(
        COMMON.iter().chain(files).copied()
            .chain(dynamic.iter().chain(extra).map(String::as_str)),
    );
    let mut h = Sha256::new();
    let mut total = 0;
    field(&mut h, b"reflex.dev.context.v1");
    field(&mut h, &git(&["rev-parse", "HEAD"])?);
    field(&mut h, &git(&["rev-parse", "--abbrev-ref", "HEAD"])?);
    let mut index_args = vec!["ls-files", "--stage", "-z", "--"];
    index_args.extend(names.iter().map(String::as_str));
    field(&mut h, &git(&index_args)?);
    let mut bytes = Vec::new();
    for file in &names {
        field(&mut h, file.as_bytes());

        let mut path = root.to_owned();
        let mut missing = false;
        for part in Path::new(file).components() {
            path.push(part);
            match metadata(&path) {
                Ok(m) if m.file_type().is_symlink() => return Err("Redirected input".into()),
                Ok(_) => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    missing = true;
                    break;
                }
                Err(e) => return Err(e.into()),
            }
        }
        if missing {
            inputs.insert(file.clone(), "missing".into());
            field(&mut h, b"missing");
            continue;
        }
        if !path.is_file() {
            return Err("Unsupported context input".into());
        }
        bytes.clear();
        fs::File::open(path)?
            .take(2_097_153)
            .read_to_end(&mut bytes)?;
        if bytes.len() > 2_097_152 {
            return Err("Context input exceeds budget".into());
        }
        total += bytes.len();
        if total > 16_777_216 {
            return Err("Component observation exceeds budget".into());
        }
        field(&mut h, b"file");
        inputs.insert(file.clone(), format!("{:x}", Sha256::digest(&bytes)));
        field(&mut h, &bytes);
        // Keep only small reusable storage for the next file; no observed
        // bytes or capacity are carried into another revision.
        if bytes.capacity() > 65_536 {
            bytes = Vec::new();
        }
    }
    Ok((format!("{:x}", h.finalize()), inputs))
}
