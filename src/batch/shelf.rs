//! Run-bound Batch receipts remain independent of optional task collections.
pub(crate) mod inventory;
use super::*;
use crate::local_dpapi;
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA: &str = "reflexcore.shelf.batch.png.v1";
const LIFETIME_MS: u64 = 86_400_000;
const MAX_BLOB: usize = 4096;
const MAX_OUTPUT: u64 = 2 * media::PIXEL_LIMIT as u64 * 4 + 256 * 1024;
type Identity = (u64, [u8; 16]);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inspect {
    run: String,
    reference: String,
}

#[derive(Default, Serialize)]
struct Inspection {
    status: &'static str,
    output: PathBuf,
    sha256: String,
    output_bytes: u64,
    observed_utc_ms: u64,
    expires_utc_ms: u64,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Stamp {
    file: Identity,
    physical: [u8; 32],
    created: u64,
    modified: u64,
    bytes: u64,
}

impl Stamp {
    fn capture(file: &File) -> Option<Self> {
        let id = ordinary(file).ok()?.parts();
        let metadata = file.metadata().ok()?;
        // A case-only rename or redirection through another spelling can
        // otherwise retain both the file ID and a resolvable old path.
        let path = local::physical(file).ok()?;
        Some(Self {
            file: id,
            physical: Sha256::digest(path.as_os_str().as_encoded_bytes()).into(),
            created: metadata.creation_time(),
            modified: metadata.last_write_time(),
            bytes: metadata.len(),
        })
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Receipt {
    schema: String,
    directory: Identity,
    output: PathBuf,
    stamp: Stamp,
    sha256: String,
    observed: u64,
    expires: u64,
}

fn now() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis()
        .try_into()
        .ok()
}

fn lower_hex(text: &str) -> bool {
    text.bytes()
        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

pub(super) fn valid_run(run: &str) -> bool {
    run.len() == 64 && lower_hex(run) && run.bytes().any(|b| b != b'0')
}

// The run secret is supplied separately and never stored in the token.
// Domain separation also prevents interchange with the media journal.
fn protect(bytes: &[u8], run: &str, encrypt: bool) -> Option<Vec<u8>> {
    if !valid_run(run) {
        return None;
    }
    let entropy = format!("{SCHEMA}:{run}");
    local_dpapi::protect(bytes, encrypt, Some(entropy.as_bytes()), MAX_BLOB)
}

impl Receipt {
    fn seal(&self, run: &str) -> Option<String> {
        use std::fmt::Write as _;
        let bytes = protect(&serde_json::to_vec(self).ok()?, run, true)?;
        if bytes.len() + 32 > MAX_BLOB {
            return None;
        }
        // Check the exact blob framing, including any extraneous trailing
        // bytes. DPAPI with run entropy provides the actual authentication.
        let mut token = format!("{:x}", Sha256::digest(&bytes));
        for byte in bytes {
            write!(token, "{byte:02x}").ok()?;
        }
        Some(token)
    }

    fn open(request: Inspect, time: u64) -> Option<Self> {
        let hex = request.reference;
        if hex.is_empty() || hex.len() > 2 * MAX_BLOB || hex.len() % 2 != 0 || !lower_hex(&hex) {
            return None;
        }
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
            .collect::<Option<Vec<_>>>()?;
        let (checksum, protected) = bytes.split_at_checked(32)?;
        if checksum != &Sha256::digest(protected)[..] {
            return None;
        }
        let record: Self =
            serde_json::from_slice(&protect(protected, &request.run, false)?).ok()?;
        if record.schema != SCHEMA
            || record.observed == 0
            || record.observed.checked_add(LIFETIME_MS)? != record.expires
            || !(record.observed..record.expires).contains(&time)
            || !(1..=MAX_OUTPUT).contains(&record.stamp.bytes)
            || record.sha256.len() != 64
            || !lower_hex(&record.sha256)
            || !record.output.is_absolute()
            || record.output.extension()? != "png"
            || !local::index_name(record.output.file_name()?.to_str()?)
        {
            return None;
        }
        Some(record)
    }

    // Keep the containing directory and the read handle pinned through any
    // subsequent collection commit. Both callers use the same content check.
    fn pin(&self) -> Option<(local::Directory, File)> {
        let folder = files::batch_folder(self.output.parent()?).ok()?;
        if local::object_identity(folder.index_handle().ok()?)
            .ok()?
            .parts()
            != self.directory
        {
            return None;
        }
        // Examine attributes first. Never acquire content from an unrelated
        // replacement, offline placeholder, link, or alternate file location.
        let pin = local::open(&self.output, false, 1).ok()?;
        if Stamp::capture(&pin)? != self.stamp {
            return None;
        }
        let file = local::open_for_readback(&self.output).ok()?;
        (Stamp::capture(&file)? == self.stamp).then_some((folder, file))
    }

    fn verify(&self) -> Option<(local::Directory, File)> {
        let (folder, mut file) = self.pin()?;
        if digest_reader(&mut file, self.stamp.bytes).ok()? != self.sha256
            || Stamp::capture(&file)? != self.stamp
            || !(self.observed..self.expires).contains(&now()?)
        {
            return None;
        }
        Some((folder, file))
    }

    fn inspect(self) -> Option<Inspection> {
        let _verified = self.verify()?;
        Some(Inspection {
            status: "verified",
            output: self.output,
            sha256: self.sha256,
            output_bytes: self.stamp.bytes,
            observed_utc_ms: self.observed,
            expires_utc_ms: self.expires,
        })
    }
}

pub(super) fn issue(
    run: &str,
    reply: &Reply,
    folder: &local::Directory,
    file: &File,
) -> Option<String> {
    let stamp = Stamp::capture(file)?;
    if reply.status != "verified" || stamp.bytes != reply.output_bytes {
        return None;
    }
    let observed = now()?;
    Receipt {
        schema: SCHEMA.into(),
        directory: local::object_identity(folder.index_handle().ok()?)
            .ok()?
            .parts(),
        output: reply.output.clone(),
        stamp,
        sha256: reply.sha256.clone(),
        observed,
        expires: observed.checked_add(LIFETIME_MS)?,
    }
    .seal(run)
}

// Delta consumes only the verified-at-publication stamp. Do not follow a
// stored path, re-open an output or expose its folder or digest to the UI.
pub(crate) struct SavedOutput {
    pub(crate) name: String,
    pub(crate) directory: Identity,
    pub(crate) file: Identity,
    pub(crate) created: u64,
    pub(crate) modified: u64,
    pub(crate) bytes: u64,
    pub(crate) observed: u64,
}

pub(crate) fn saved_outputs(run: &str, references: &[String]) -> Option<Vec<SavedOutput>> {
    if !valid_run(run) || !(1..=16).contains(&references.len()) {
        return None;
    }
    let time = now()?;
    let mut files = std::collections::BTreeSet::new();
    let mut outputs = Vec::with_capacity(references.len());
    for reference in references {
        let record = Receipt::open(
            Inspect {
                run: run.to_owned(),
                reference: reference.clone(),
            },
            time,
        )?;
        if record.stamp.file.0 != record.directory.0 || !files.insert(record.stamp.file) {
            return None;
        }
        outputs.push(SavedOutput {
            name: record.output.file_name()?.to_str()?.to_owned(),
            directory: record.directory,
            file: record.stamp.file,
            created: record.stamp.created,
            modified: record.stamp.modified,
            bytes: record.stamp.bytes,
            observed: record.observed,
        });
    }
    Some(outputs)
}

fn execute() -> Option<Inspection> {
    let mut input = Vec::new();
    io::stdin()
        .lock()
        .take(16_385)
        .read_to_end(&mut input)
        .ok()?;
    if input.len() > 16_384 || input.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
        return None;
    }
    Receipt::open(serde_json::from_slice(&input).ok()?, now()?)?.inspect()
}

pub(crate) fn run() -> crate::Result<()> {
    let result = execute().unwrap_or_else(|| Inspection {
        status: "unavailable",
        ..Default::default()
    });
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_and_lifetime_are_required_before_inspection() {
        let run = "12".repeat(32);
        let receipt = Receipt {
            schema: SCHEMA.into(),
            directory: (1, [1; 16]),
            output: PathBuf::from(r"C:\owned\batch.png"),
            stamp: Stamp {
                file: (1, [2; 16]),
                physical: [3; 32],
                created: 4,
                modified: 5,
                bytes: 42,
            },
            sha256: "ab".repeat(32),
            observed: 100,
            expires: 100 + LIFETIME_MS,
        };
        let sealed = receipt.seal(&run).unwrap();
        let open = |key: &str, token: &str, time| {
            Receipt::open(
                Inspect {
                    run: key.to_owned(),
                    reference: token.to_owned(),
                },
                time,
            )
        };
        let mut decoded = open(&run, &sealed, 100).unwrap();
        assert!(decoded.stamp == receipt.stamp);
        decoded.stamp.file.1[0] ^= 1;
        assert!(decoded.stamp != receipt.stamp);
        assert!(open(&run, &sealed, receipt.expires - 1).is_some());
        assert!(open(&run, &sealed, 99).is_none());
        assert!(open(&run, &sealed, receipt.expires).is_none());
        assert!(open(&"34".repeat(32), &sealed, 100).is_none());
        let mut corrupt = sealed.clone();
        let i = sealed.len() / 2;
        corrupt.replace_range(i..i + 1, if &sealed[i..i + 1] == "0" { "1" } else { "0" });
        assert!(open(&run, &corrupt, 100).is_none());
        assert!(open(&run, &format!("{sealed}00"), 100).is_none());
        assert!(open(&run, &"a".repeat(8194), 100).is_none());
    }

    #[test]
    fn legacy_batch_reply_never_exposes_a_reference() {
        let mut reply = failure(INVALID);
        let legacy = serde_json::to_value(&reply).unwrap();
        assert_eq!(legacy.as_object().unwrap().len(), 10);
        assert!(legacy.get("reference").is_none());
        reply.reference = Some(String::new());
        assert_eq!(serde_json::to_value(reply).unwrap()["reference"], "");
    }

    #[test]
    fn preview_cannot_request_a_shelf_reference() {
        let mut input = serde_json::json!({
            "action":"preview", "source":"", "folder":"", "compression":"balanced"
        });
        assert!(serde_json::from_value::<Request>(input.clone())
            .unwrap()
            .run
            .is_none());
        input["run"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<Request>(input.clone()).is_err());
        input["run"] = "ab".repeat(32).into();
        let request = serde_json::from_value(input).unwrap();
        assert!(
            matches!(process(request, &AtomicBool::new(false)), Err(reason) if reason.contains("Shelf"))
        );
    }
}
