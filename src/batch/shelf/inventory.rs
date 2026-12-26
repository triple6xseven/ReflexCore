//! Each request carries the owner's capability. Only explicit add/import,
//! check, thumbnail, share and bound Batch requests open files. Listing reports prior observations.
use super::*;
use crate::browser_media::{MediaSelection, Publication};
use serde_json::json;
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

mod store;
mod thumbnail;
pub(crate) use thumbnail::subject_pixels;

const FILE_SCHEMA: &str = "reflexcore.shelf.file.v1";
const MAX_FILE: u64 = 64 * 1024 * 1024;
const MAX_INPUT: usize = 256 * 1024;
const MAX_REPLY: usize = 1024 * 1024;
const COLLECTIONS: usize = 16;
const ITEMS: usize = 32;
const INVALID: &str = "invalid";
const MISSING: &str = "missing";
const UNAVAILABLE: &str = "unavailable";
const LIMIT: &str = "limit";

const RESELECT: &str =
    "Shelf changed or is unavailable. Remove this input and add it again from Shelf.";

// Batch receives an explicit item capability instead of a path hint. The
// owner key travels through the native input pipe, never the command line.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::batch) struct Selection {
    owner: String,
    revision: u64,
    id: String,
    item: String,
}

pub(in crate::batch) struct Selected {
    key: Selection,
    receipt: Receipt,
}

impl Selection {
    fn current<T>(&self, use_item: impl FnOnce(&Receipt) -> Checked<T>) -> Checked<T> {
        let home = std::env::var_os("LOCALAPPDATA").ok_or(RESELECT)?;
        let (_guard, data) = store::Journal::open(Path::new(&home)).map_err(|_| RESELECT)?;
        let mut view = data.read(&self.owner).map_err(|_| RESELECT)?;
        use_item(self.admit(&mut view, now().ok_or(RESELECT)?)?)
    }

    fn admit<'a>(&self, view: &'a mut View, time: u64) -> Checked<&'a Receipt> {
        if view.revision != self.revision || view.prune(time) {
            return Err(RESELECT);
        }
        let entry = view
            .collection(&self.id)
            .and_then(|c| c.find(&self.item))
            .map_err(|_| RESELECT)?;
        if (entry.schema != FILE_SCHEMA && entry.schema != SCHEMA)
            || !(entry.observed..entry.expires).contains(&time)
            || !(1..=MAX_SOURCE).contains(&entry.stamp.bytes)
        {
            return Err(RESELECT);
        }
        Ok(entry)
    }

    pub(in crate::batch) fn resolve(self) -> Checked<(PathBuf, Selected)> {
        if !valid_run(&self.owner) || self.revision == 0 {
            return Err(RESELECT);
        }
        validate_id(&self.id).map_err(|_| RESELECT)?;
        validate_id(&self.item).map_err(|_| RESELECT)?;
        let receipt = self.current(|entry| Ok(entry.clone()))?;
        if receipt.schema != FILE_SCHEMA {
            return Err(RESELECT);
        }
        Ok((receipt.output.clone(), Selected { key: self, receipt }))
    }
}

impl Selected {
    // Check attributes before Batch reads bytes from the pinned input.
    pub(in crate::batch) fn check(&self, parent: Identity, file: &File) -> Checked<()> {
        if parent != self.receipt.directory
            || Stamp::capture(file).as_ref() != Some(&self.receipt.stamp)
        {
            return Err(RESELECT);
        }
        Ok(())
    }

    pub(in crate::batch) fn bind(&self, digest: &str, proof: &mut Vec<u8>) -> Checked<()> {
        if digest != self.receipt.sha256 {
            return Err(RESELECT);
        }
        serde_json::to_writer(
            proof,
            &("reflexcore.shelf.input.v1", &self.key, &self.receipt),
        )
        .map_err(|_| RESELECT)
    }

    // Do not block inventory edits during decoding or compression. Serialize
    // the final authorization check and publication with remove/drop.
    pub(in crate::batch) fn while_current<T>(
        &self,
        apply: impl FnOnce() -> Checked<T>,
    ) -> Checked<T> {
        self.key.current(|latest| {
            if latest != &self.receipt {
                return Err(RESELECT);
            }
            apply()
        })
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Thumbnail(Selection),
    List {
        owner: String,
    },
    Create {
        owner: String,
        revision: u64,
        name: String,
    },
    Add {
        owner: String,
        revision: u64,
        id: String,
        paths: Vec<String>,
    },
    Media {
        owner: String,
        revision: u64,
        id: String,
        job: MediaSelection,
    },
    Indexed {
        owner: String,
        revision: u64,
        id: String,
        selection: files::ShelfSelection,
    },
    Import {
        owner: String,
        revision: u64,
        id: String,
        run: String,
        references: Vec<String>,
    },
    Check {
        owner: String,
        revision: u64,
        id: String,
        item: String,
    },
    Remove {
        owner: String,
        revision: u64,
        id: String,
        item: String,
    },
    Drop {
        owner: String,
        revision: u64,
        id: String,
    },
    Share {
        owner: String,
        revision: u64,
        id: String,
        item: String,
        target: String,
        name: String,
    },
}

impl Command {
    fn scope(&self) -> Checked<(&str, Option<u64>)> {
        let (owner, revision) = match self {
            Self::List { owner } => (owner, None),
            Self::Thumbnail(key) => (&key.owner, Some(key.revision)),
            Self::Create {
                owner, revision, ..
            }
            | Self::Check {
                owner, revision, ..
            }
            | Self::Add {
                owner, revision, ..
            }
            | Self::Media {
                owner, revision, ..
            }
            | Self::Indexed {
                owner, revision, ..
            }
            | Self::Import {
                owner, revision, ..
            }
            | Self::Remove {
                owner, revision, ..
            }
            | Self::Drop {
                owner, revision, ..
            }
            | Self::Share {
                owner, revision, ..
            } => (owner, Some(*revision)),
        };
        if !valid_run(owner) {
            return Err(INVALID);
        }
        match self {
            Self::Import { run, .. } if !valid_run(run) || run == owner => return Err(INVALID),
            Self::Share { target, .. } if !valid_run(target) || target == owner => {
                return Err(INVALID)
            }
            Self::Add { paths: inputs, .. }
            | Self::Import {
                references: inputs, ..
            } => {
                if inputs.is_empty() {
                    return Err(INVALID);
                }
                if inputs.len() > 16 {
                    return Err(LIMIT);
                }
            }
            _ => (),
        }
        Ok((owner, revision))
    }
}

fn random_id() -> Checked<String> {
    let mut bytes = [0; 16];
    if unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.0 < 0 {
        return Err(UNAVAILABLE);
    }
    Ok(format!("{:032x}", u128::from_le_bytes(bytes)))
}

fn validate_id(id: &str) -> Checked<()> {
    (id.len() == 32 && lower_hex(id))
        .then_some(())
        .ok_or(INVALID)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name == name.trim()
        && name.chars().count() <= 48
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    id: String,
    receipt: Receipt,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Collection {
    id: String,
    name: String,
    expires: u64,
    items: Vec<Item>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct View {
    revision: u64,
    collections: Vec<Collection>,
}

impl View {
    fn create(&mut self, name: &str, time: u64) -> Checked<&mut Collection> {
        if !valid_name(name)
            || self
                .collections
                .iter()
                .any(|c| c.name.to_uppercase() == name.to_uppercase())
        {
            return Err(INVALID);
        }
        if self.collections.len() >= COLLECTIONS {
            return Err(LIMIT);
        }
        self.collections.push(Collection {
            id: random_id()?,
            name: name.to_owned(),
            expires: time.checked_add(LIFETIME_MS).ok_or(UNAVAILABLE)?,
            items: vec![],
        });
        self.collections.last_mut().ok_or(UNAVAILABLE)
    }

    fn collection(&mut self, id: &str) -> Checked<&mut Collection> {
        validate_id(id)?;
        self.collections
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or(MISSING)
    }

    fn prune(&mut self, time: u64) -> bool {
        let count = self.collections.len();
        self.collections.retain(|c| c.expires > time);
        let mut changed = self.collections.len() != count;
        for c in &mut self.collections {
            let count = c.items.len();
            c.items.retain(|item| item.receipt.expires > time);
            changed |= count != c.items.len();
        }
        changed
    }

    fn deadline(&self) -> u64 {
        self.collections.iter().fold(u64::MAX, |until, c| {
            c.items.iter().fold(until.min(c.expires), |until, item| {
                until.min(item.receipt.expires)
            })
        })
    }

    fn reply(&self) -> Checked<Vec<u8>> {
        let collections: Vec<_> = self
            .collections
            .iter()
            .map(|c| {
                let items: Vec<_> = c
                    .items
                    .iter()
                    .map(|i| {
                        let r = &i.receipt;
                        let kind = if r.schema == SCHEMA {
                            "batch_png"
                        } else {
                            "file"
                        };
                        json!({
                            "id":i.id, "kind":kind, "path":r.output, "bytes":r.stamp.bytes,
                            "observed_utc_ms":r.observed, "expires_utc_ms":r.expires
                        })
                    })
                    .collect();
                json!({"id":c.id,"name":c.name,"items":items})
            })
            .collect();
        let data = serde_json::to_vec(
            &json!({"status":"ok","revision":self.revision,"collections":collections}),
        )
        .map_err(|_| UNAVAILABLE)?;
        if data.len() >= MAX_REPLY {
            return Err(LIMIT);
        }
        Ok(data)
    }
}

fn same_reference(left: &Receipt, right: &Receipt) -> bool {
    left.stamp.file == right.stamp.file
        || left.output.to_string_lossy().to_uppercase()
            == right.output.to_string_lossy().to_uppercase()
}

impl Collection {
    fn check_insert(&self, receipt: &Receipt) -> Checked<()> {
        if self.items.len() >= ITEMS {
            return Err(LIMIT);
        }
        if self
            .items
            .iter()
            .any(|i| same_reference(&i.receipt, receipt))
        {
            return Err(INVALID);
        }
        Ok(())
    }

    fn insert(&mut self, mut receipt: Receipt) -> Checked<()> {
        self.check_insert(&receipt)?;
        receipt.expires = receipt.expires.min(self.expires);
        self.items.push(Item {
            id: random_id()?,
            receipt,
        });
        Ok(())
    }

    fn index(&self, id: &str) -> Checked<usize> {
        validate_id(id)?;
        self.items.iter().position(|i| i.id == id).ok_or(MISSING)
    }

    fn find(&self, id: &str) -> Checked<&Receipt> {
        Ok(&self.items[self.index(id)?].receipt)
    }
}

fn file_name(path: &Path) -> Checked<&str> {
    let text = path.to_str().ok_or(UNAVAILABLE)?;
    if text.len() > 1024 {
        return Err(LIMIT);
    }
    if !path.is_absolute()
        || text.ends_with(['\\', '/'])
        || text.split(['\\', '/']).any(|s| matches!(s, "." | ".."))
    {
        return Err(UNAVAILABLE);
    }
    path.file_name()
        .and_then(|name| name.to_str())
        .filter(|s| local::index_name(s))
        .ok_or(UNAVAILABLE)
}

// Check both the selected name and Windows' normalized spelling, including
// aliases, before acquiring content. batch_folder also checks the ancestors.
fn eligible(path: &Path) -> Checked<()> {
    let name = file_name(path)?.to_ascii_lowercase();
    if matches!(
        name.as_str(),
        ".git-credentials"
            | ".env"
            | ".netrc"
            | "_netrc"
            | "credentials"
            | "id_rsa"
            | "id_ed25519"
            | "login data"
            | "cookies"
            | "ntuser.dat"
    ) || name.starts_with(".env.")
        || name.ends_with(".key")
        || name.ends_with(".pfx")
        || name.ends_with(".pem")
    {
        return Err(UNAVAILABLE);
    }
    Ok(())
}

type Pin = (local::Directory, File);

enum Source<'a> {
    Dropped(&'a Path),
    Download(&'a Publication),
    Indexed(&'a files::PinnedEntry),
}

struct PinnedSource {
    directory: Identity,
    output: PathBuf,
    stamp: Stamp,
    pin: Pin,
}

fn open_source(source: &Source<'_>) -> Checked<PinnedSource> {
    let path = match source {
        Source::Dropped(path) => *path,
        Source::Download(p) => &p.output,
        Source::Indexed(selected) => selected.shelf_path(),
    };
    eligible(path)?;
    let folder = files::batch_folder(path.parent().ok_or(UNAVAILABLE)?).map_err(|_| UNAVAILABLE)?;
    let output = folder.path.join(file_name(path)?);
    let pin = local::open(&output, false, 1).map_err(|_| UNAVAILABLE)?;
    let stamp = Stamp::capture(&pin).ok_or(UNAVAILABLE)?;
    if stamp.bytes > MAX_FILE {
        return Err(LIMIT);
    }
    let directory = folder
        .index_handle()
        .and_then(local::object_identity)
        .map_err(|_| UNAVAILABLE)?
        .parts();
    // Refuse a different object before opening a byte reader, including
    // an identical copy put back under the downloaded name.
    if let Source::Indexed(selected) = source {
        if !selected
            .matches_shelf_handles(folder.index_handle().map_err(|_| UNAVAILABLE)?, &pin)
            .map_err(|_| UNAVAILABLE)?
        {
            return Err(UNAVAILABLE);
        }
    }
    if let Source::Download(p) = source {
        if p.directory != directory || p.file != stamp.file || p.bytes != stamp.bytes {
            return Err(UNAVAILABLE);
        }
    }
    let physical = local::physical(&pin).map_err(|_| UNAVAILABLE)?;
    eligible(&physical)?;
    let file = local::open_for_readback(&output).map_err(|_| UNAVAILABLE)?;
    if Stamp::capture(&file).as_ref() != Some(&stamp) {
        return Err(UNAVAILABLE);
    }
    Ok(PinnedSource {
        directory,
        output,
        stamp,
        pin: (folder, file),
    })
}

// The same checks as a download offered to Shelf, without creating an
// inventory, storing a path, or reading a second copy for the digest.
pub(crate) fn render_download(download: &Publication) -> Checked<serde_json::Value> {
    let PinnedSource {
        output,
        stamp,
        pin: (_folder, mut file),
        ..
    } = open_source(&Source::Download(download))?;
    thumbnail::frame(&output, &stamp, &download.sha256, &mut file, (96, 64))
}

fn observe(source: Source<'_>) -> Checked<(Receipt, Pin)> {
    let PinnedSource {
        directory,
        output,
        stamp,
        pin: (folder, mut file),
    } = open_source(&source)?;
    let sha256 = digest_reader(&mut file, stamp.bytes).map_err(|_| UNAVAILABLE)?;
    if Stamp::capture(&file).as_ref() != Some(&stamp)
        || matches!(&source, Source::Download(p) if p.sha256 != sha256)
    {
        return Err(UNAVAILABLE);
    }
    let observed = now().ok_or(UNAVAILABLE)?;
    let receipt = Receipt {
        schema: FILE_SCHEMA.into(),
        directory,
        output,
        stamp,
        sha256,
        observed,
        expires: observed.checked_add(LIFETIME_MS).ok_or(UNAVAILABLE)?,
    };
    Ok((receipt, (folder, file)))
}

// Opening and hashing sources may involve up to sixteen 64 MiB inputs.
// Never hold the global inventory lock during that work. The snapshot is
// used solely to prepare evidence; a second read of the owner's revision
// and lease authorizes the actual commit.
type Observations = Vec<(Receipt, Pin)>;

fn prepare(command: &Command, view: &mut View, home: &Path, time: u64) -> Checked<Observations> {
    let mut observations = Vec::new();
    let mut add = |collection: &Collection, observed: (Receipt, Pin)| -> Checked<()> {
        collection.check_insert(&observed.0)?;
        if observations
            .iter()
            .any(|(r, _)| same_reference(r, &observed.0))
        {
            return Err(INVALID);
        }
        observations.push(observed);
        Ok(())
    };
    let capacity = |collection: &Collection, count: usize| {
        if collection.items.len().saturating_add(count) > ITEMS {
            Err(LIMIT)
        } else {
            Ok(())
        }
    };
    match command {
        Command::Add { id, paths, .. } => {
            let c = view.collection(id)?;
            capacity(c, paths.len())?;
            for input in paths {
                add(c, observe(Source::Dropped(Path::new(input)))?)?;
            }
        }
        Command::Media { id, job, .. } => {
            let c = view.collection(id)?;
            capacity(c, 1)?;
            let publication = job.retained(home).map_err(|_| UNAVAILABLE)?;
            let observed = observe(Source::Download(&publication))?;
            add(c, observed)?;
        }
        Command::Indexed { id, selection, .. } => {
            let c = view.collection(id)?;
            capacity(c, 1)?;
            let selected = selection.pin().map_err(|_| UNAVAILABLE)?;
            let observed = observe(Source::Indexed(&selected))?;
            add(c, observed)?;
        }
        Command::Import {
            id,
            run,
            references,
            ..
        } => {
            let c = view.collection(id)?;
            capacity(c, references.len())?;
            for reference in references {
                let r = Receipt::open(
                    Inspect {
                        run: run.clone(),
                        reference: reference.clone(),
                    },
                    time,
                )
                .ok_or(UNAVAILABLE)?;
                file_name(&r.output)?;
                let pin = r.verify().ok_or(UNAVAILABLE)?;
                add(c, (r, pin))?;
            }
        }
        Command::Check { id, item, .. } | Command::Share { id, item, .. } => {
            let r = view.collection(id)?.find(item)?;
            observations.push((r.clone(), r.verify().ok_or(UNAVAILABLE)?));
        }
        _ => return Err(INVALID),
    }
    Ok(observations)
}

fn load(
    data: &mut store::Inventory,
    owner: &str,
    revision: Option<u64>,
    time: u64,
) -> Checked<(View, bool, bool)> {
    let dirty = data.prune(time);
    let mut view = data.read(owner)?;
    if revision.is_some_and(|r| r != view.revision) {
        return Err("conflict");
    }
    let expired = view.prune(time);
    // Let list expose the new revision first. Never return a successful
    // check against a different snapshot than the one the caller chose.
    if expired && revision.is_some() {
        return Err("conflict");
    }
    Ok((view, dirty, expired))
}

fn process(command: Command, home: &Path) -> Checked<Vec<u8>> {
    process_with_checkpoint(command, home, || {})
}

// The fixture callback runs with evidence pinned but before reacquiring the
// lock. Native calls pass a no-op; there is no wire-level test switch.
fn process_with_checkpoint(
    command: Command,
    home: &Path,
    checkpoint: impl FnOnce(),
) -> Checked<Vec<u8>> {
    let (owner, revision) = command.scope()?;
    let requires_bytes = matches!(
        command,
        Command::Add { .. }
            | Command::Media { .. }
            | Command::Indexed { .. }
            | Command::Import { .. }
            | Command::Check { .. }
            | Command::Share { .. }
    );
    let _observation = if requires_bytes {
        Some(store::observation_lease(home)?)
    } else {
        None
    };
    let (mut journal, mut data) = store::Journal::open(home)?;
    let mut time = now().ok_or(UNAVAILABLE)?;
    let (mut view, mut dirty, mut expired) = load(&mut data, owner, revision, time)?;
    let evidence = if requires_bytes {
        drop(journal);
        drop(data);
        let prepared = prepare(&command, &mut view, home, time)?;
        checkpoint();
        drop(view);
        (journal, data) = store::Journal::open(home)?;
        time = now().ok_or(UNAVAILABLE)?;
        // Another owner may have mutated the global generation. Commit only
        // into the refreshed envelope; a same-owner edit invalidates this call.
        (view, dirty, expired) = load(&mut data, owner, revision, time)?;
        for (r, (_folder, file)) in &prepared {
            if !(r.observed..r.expires).contains(&time)
                || Stamp::capture(file).as_ref() != Some(&r.stamp)
            {
                return Err(UNAVAILABLE);
            }
        }
        prepared
    } else {
        Vec::new()
    };

    let mutation = !matches!(command, Command::List { .. } | Command::Check { .. });
    match &command {
        Command::Thumbnail(key) => {
            let receipt = key.admit(&mut view, time).map_err(|_| UNAVAILABLE)?.clone();
            drop(journal);
            return thumbnail::render(Selected {
                key: key.clone(),
                receipt,
            });
        }
        Command::List { .. } => (),
        Command::Create { name, .. } => {
            view.create(name, time)?;
        }
        // Recheck the revocable selection AFTER the unlocked interval, with
        // the refreshed inventory and the original source handles pinned.
        Command::Media { id, job, .. } => {
            let (r, _) = evidence.first().ok_or(UNAVAILABLE)?;
            let p = job.retained(home).map_err(|_| UNAVAILABLE)?;
            if p.output != r.output || p.directory != r.directory || p.file != r.stamp.file
                || p.bytes != r.stamp.bytes || p.sha256 != r.sha256
            {
                return Err(UNAVAILABLE);
            }
            view.collection(id)?.insert(r.clone())?;
        }
        Command::Indexed { id, selection, .. } => {
            let (r, (folder, file)) = evidence.first().ok_or(UNAVAILABLE)?;
            let current = selection.pin().map_err(|_| UNAVAILABLE)?;
            if !current
                .matches_shelf_handles(folder.index_handle().map_err(|_| UNAVAILABLE)?, file)
                .map_err(|_| UNAVAILABLE)?
            {
                return Err(UNAVAILABLE);
            }
            view.collection(id)?.insert(r.clone())?;
        }
        Command::Add { id, .. } | Command::Import { id, .. } => {
            let collection = view.collection(id)?;
            for (r, _pin) in &evidence {
                collection.insert(r.clone())?;
            }
        }
        Command::Check { id, item, .. } | Command::Share { id, item, .. } => {
            let r = view.collection(id)?.find(item)?;
            if evidence.first().map(|(receipt, _)| receipt) != Some(r) {
                return Err("conflict");
            }
            if let Command::Share { target, name, .. } = &command {
                let mut recipient = data.read(target)?;
                recipient.prune(time);
                let collection = recipient.create(name, time)?;
                collection.expires = r.expires;
                collection.insert(r.clone())?;
                data.write(target, &mut recipient, time, true)?;
            }
        }
        Command::Remove { id, item, .. } => {
            let c = view.collection(id)?;
            let index = c.index(item)?;
            c.items.remove(index);
        }
        Command::Drop { id, .. } => {
            view.collection(id)?;
            view.collections.retain(|c| c.id != *id);
        }
    }
    if mutation || expired {
        data.write(owner, &mut view, time, mutation)?;
        dirty = true;
    }
    let reply = view.reply()?;
    let deadline = view.deadline();
    // Evidence pins remain alive through this commit, preventing ordinary
    // replacement, writes or ancestor renames after the independent check.
    if dirty {
        journal.commit(&mut data, time, deadline)?;
    } else if now().ok_or(UNAVAILABLE)? >= deadline {
        return Err(UNAVAILABLE);
    }
    Ok(reply)
}

fn execute() -> Checked<Vec<u8>> {
    let input = crate::studio_text_wire::document(io::stdin().lock(), MAX_INPUT)
        .map_err(|_| INVALID)?;
    if input.len() > MAX_INPUT {
        return Err(LIMIT);
    }
    if input.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
        return Err(INVALID);
    }
    let request = serde_json::from_slice(&input).map_err(|_| INVALID)?;
    let home = std::env::var_os("LOCALAPPDATA").ok_or(UNAVAILABLE)?;
    process(request, Path::new(&home))
}

pub(crate) fn run() -> crate::Result<()> {
    let result = execute().unwrap_or_else(|status| {
        json!({"status":status,"revision":0,"collections":[]})
            .to_string()
            .into_bytes()
    });
    let mut output = io::stdout().lock();
    output.write_all(&result)?;
    writeln!(output)?;
    Ok(())
}

#[cfg(test)]
mod tests;
