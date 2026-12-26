//! Durable, single-consumer image queue. A manual save has its own ownership
//! lease and never becomes background work, even after a crash.
use super::*;
use journal::{Edit, Journal, ERROR};
use serde_json::{json, Value};

pub(crate) mod automatic;
mod retention;
mod subjects;
use retention::Receipt;

const MANUAL: &str = "manual.lock";
const WORKER: &str = "worker.lock";
const STOPPED_PUBLICATION: &str = "Image found after Stop. Check the destination before retrying.";
pub(super) const MAX_JOBS: usize = 50;
type Identity = (u64, [u8; 16]);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Queue {
    pub version: u8,
    paused: bool,
    pub jobs: Vec<Job>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    automatic: Option<automatic::Rule>,
}

impl Default for Queue {
    fn default() -> Self {
        Self {
            version: 1,
            paused: false,
            jobs: vec![],
            automatic: None,
        }
    }
}

// Declaration order is scheduling order. Only overrides on pending jobs
// need a field on disk. Untouched and drained queues retain the v1 shape.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", try_from = "String")]
enum Priority {
    High,
    #[default]
    Normal,
    Low,
}

impl Priority {
    fn is_normal(&self) -> bool {
        *self == Self::Normal
    }
}

impl TryFrom<String> for Priority {
    type Error = &'static str;

    fn try_from(value: String) -> Checked<Self> {
        match value.as_str() {
            "high" => Ok(Self::High),
            "normal" => Ok(Self::Normal),
            "low" => Ok(Self::Low),
            _ => Err("Invalid download priority."),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PriorityChange {
    id: String,
    priority: Priority,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CancelDownload {
    id: String,
    status: String,
}

// A transient progress hint has no publication authority. Only seal() can
// supply stage, bytes and a digest to the independent recovery path.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Transfer {
    file: Identity,
    expected: Option<u64>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Job {
    pub id: String,
    pub request: Request,
    folder: Identity,
    background: bool,
    #[serde(default, skip_serializing_if = "Priority::is_normal")]
    priority: Priority,
    cancelled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rule: Option<String>,
    status: String,
    reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transfer: Option<Transfer>,
    stage: Option<Identity>,
    bytes: u64,
    sha256: String,
}

// A caller can repeat the visible queue row, never supply a path or digest.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MediaSelection {
    id: String,
    name: String,
    bytes: u64,
    width: u32,
    height: u32,
}

#[derive(PartialEq)]
pub(crate) struct Publication {
    pub output: PathBuf,
    pub directory: Identity,
    pub file: Identity,
    pub bytes: u64,
    pub sha256: String,
}

impl MediaSelection {
    pub(crate) fn retained(&self, home: &Path) -> Checked<Publication> {
        if !valid_job_id(&self.id) || !(1..=BYTE_LIMIT).contains(&self.bytes) {
            return Err(ERROR);
        }
        // Take a single read-only view. Release the queue lock before any
        // source access. A retained completion still needs a fresh file check.
        Journal::at(home)?.read(|queue| {
            let mut matching = queue.jobs.iter().filter(|j| j.id == self.id);
            let job = matching.next().ok_or(ERROR)?;
            let request = &job.request;
            if matching.next().is_some()
                || !job.verified()
                || job.bytes != self.bytes
                || request.output.file_name().and_then(|f| f.to_str()) != Some(self.name.as_str())
                || request.width != self.width
                || request.height != self.height
                || job.sha256.len() != 64
            {
                return Err(ERROR);
            }
            Ok(Publication {
                output: request.output.clone(),
                directory: job.folder,
                file: job.stage.ok_or(ERROR)?,
                bytes: job.bytes,
                sha256: job.sha256.clone(),
            })
        })
    }
}

fn valid_job_id(id: &str) -> bool {
    id.len() == 56
        && id
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn folder_id(folder: &scope::Directory) -> Checked<Identity> {
    let dir = folder.index_handle().map_err(|_| TARGET)?;
    Ok(scope::object_identity(dir).map_err(|_| TARGET)?.parts())
}

impl Job {
    fn approve(mut request: Request, background: bool) -> Checked<Self> {
        request.source()?;
        let (folder, output) = destination(&request.output)?;
        request.output = output;
        Ok(Self {
            id: task_integrity::run_id(),
            request,
            folder: folder_id(&folder)?,
            background,
            priority: Priority::Normal,
            cancelled: false,
            rule: None,
            status: if background { "queued" } else { "downloading" }.into(),
            reason: String::new(),
            transfer: None,
            stage: None,
            bytes: 0,
            sha256: String::new(),
        })
    }

    pub fn check_parent(&self, parent: &scope::Directory) -> Checked<()> {
        if folder_id(parent)? != self.folder {
            return Err("The approved folder has changed. Review the destination again.");
        }
        Ok(())
    }

    fn running(&self) -> bool {
        matches!(self.status.as_str(), "downloading" | "verifying")
    }

    fn pending(&self) -> bool {
        self.background && !self.cancelled && self.status == "queued"
    }

    fn update(&mut self, status: &str, reason: &str) -> bool {
        if self.status == status
            && self.reason == reason
            && self.transfer.is_none()
            && (status == "queued" || (self.priority.is_normal() && self.request.url.is_empty()))
        {
            return false;
        }
        self.transfer = None;
        self.status = status.into();
        self.reason = reason.into();
        if status != "queued" {
            self.priority = Priority::Normal;
            self.request.url.clear();
        }
        true
    }

    fn receipt(&self) -> Receipt {
        Receipt::from_record(&self.status, self.cancelled)
    }

    fn verified(&self) -> bool {
        self.receipt() == Receipt::Verified
    }

    fn cancelled_before_publication(&self) -> bool {
        // A persisted Stop before the seal rules out publication. A sealed
        // job may have crossed the publication boundary even if Stop arrived.
        self.background && self.cancelled && self.stage.is_none()
    }

    fn visible_status(&self, stale: bool) -> (&str, &str) {
        if stale {
            if self.cancelled_before_publication() {
                return (
                    "interrupted",
                    "Cancellation recorded before publication. Use Check interrupted to finalize.",
                );
            }
            return ("interrupted", "Use Check interrupted to verify the result.");
        }
        if self.background && self.cancelled && self.status == "downloading" {
            return (
                "cancelling",
                "Waiting for the worker to stop this download.",
            );
        }
        // Older journals and interrupted workers may prove the file matches
        // without proving which won the race between Stop and publication.
        if self.status == "verified" && !self.verified() {
            return ("unconfirmed", STOPPED_PUBLICATION);
        }
        (&self.status, &self.reason)
    }

    fn require_active(&self) -> Checked<()> {
        if self.cancelled || !self.running() {
            Err(CANCEL)
        } else {
            Ok(())
        }
    }

    fn progress(&self) -> Option<Value> {
        let transfer = self.transfer.as_ref()?;
        if self.status != "downloading"
            || self.cancelled
            || self.stage.is_some()
            || self.bytes != 0
            || !valid_job_id(&self.id)
        {
            return None;
        }
        let parent = scope::Directory::owned_parent(self.request.output.parent()?).ok()?;
        parent.check_index_path(UNSAFE_ATTRIBUTES).ok()?;
        self.check_parent(&parent).ok()?;
        let partial = parent
            .path
            .join(format!(".reflex-media-{}.partial", self.id));
        // Directory listing sizes may lag on NTFS. Query the open file by
        // attributes only, sharing the worker's write and rename access.
        let file = scope::open(&partial, false, 7).ok()?;
        let info = file.metadata().ok()?;
        if info.file_attributes() & UNSAFE_ATTRIBUTES != 0
            || scope::file_identity(&file).ok()?.parts() != transfer.file
            || info.len() > BYTE_LIMIT
            || transfer
                .expected
                .is_some_and(|size| !(1..=BYTE_LIMIT).contains(&size) || info.len() > size)
        {
            return None;
        }
        Some(json!({"received":info.len(), "expected":transfer.expected}))
    }

    fn checked_publication(&self) -> Checked<(scope::Directory, File)> {
        self.publication_while(|| Ok(()))
    }

    fn publication_while(
        &self,
        check: impl Fn() -> Checked<()>,
    ) -> Checked<(scope::Directory, File)> {
        let path = &self.request.output;
        let parent =
            scope::Directory::owned_parent(path.parent().ok_or(TARGET)?).map_err(|_| TARGET)?;
        parent
            .check_index_path(UNSAFE_ATTRIBUTES)
            .map_err(|_| TARGET)?;
        self.check_parent(&parent)?;
        let pin = scope::open(path, false, 1).map_err(|_| WRITE)?;
        let id = scope::file_identity(&pin).map_err(|_| WRITE)?;
        if Some(id.parts()) != self.stage
            || !(1..=BYTE_LIMIT).contains(&self.bytes)
            || pin.metadata().map_err(|_| WRITE)?.file_attributes() & UNSAFE_ATTRIBUTES != 0
        {
            return Err(WRITE);
        }
        let witness = Witness {
            bytes: self.bytes,
            sha256: self.sha256.clone(),
        };
        let reader = scope::open_for_readback(path).map_err(|_| WRITE)?;
        let file = witness.verify_while(reader, id, check)?;
        Ok((parent, file))
    }

    fn matches_publication(&self) -> Checked<()> {
        let (_folder, file) = self.checked_publication()?;
        let (_tx, stop) = watch::channel(());
        self.request.check_image(file, &stop)
    }

    fn reconcile(&mut self) -> bool {
        // Always repeat the independent check: an unconfirmed file might now
        // be available. Persist a new envelope only if the observation differs.
        let (status, reason) = if self.cancelled_before_publication() {
            ("cancelled", "Cancelled before publication. No new download.")
        } else if self.stage.is_none() {
            (
                "interrupted",
                "Stopped before publication. Review again to retry.",
            )
        } else if self.matches_publication().is_ok() {
            // Readback proves these bytes exist, not whether Stop or publication won.
            if self.cancelled {
                ("unconfirmed", STOPPED_PUBLICATION)
            } else {
                (
                    "verified",
                    "Recovered by checking the published image. No new download.",
                )
            }
        } else {
            (
                "unconfirmed",
                "Check the destination before retrying. Nothing was replayed.",
            )
        };
        self.update(status, reason)
    }
}

impl Queue {
    fn add(&mut self, mut job: Job) -> Checked<()> {
        if self.jobs.iter().any(|other| {
            other.folder == job.folder
                && other
                    .request
                    .output
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_uppercase()
                    == job
                        .request
                        .output
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_uppercase()
                && (other.running() || other.status == "queued")
        }) {
            return Err("This destination is already pending. Check interrupted saves first.");
        }
        if self.jobs.len() >= MAX_JOBS {
            let at = self
                .jobs
                .iter()
                .position(|j| j.receipt().evictable())
                .ok_or("Media history is full. Check interrupted saves or finish queued files.")?;
            self.jobs.remove(at);
        }
        if !job.background {
            job.request.url.clear();
        }
        self.jobs.push(job);
        Ok(())
    }

    fn job(&self, id: &str) -> Checked<&Job> {
        self.jobs.iter().find(|job| job.id == id).ok_or(ERROR)
    }

    fn job_mut(&mut self, id: &str) -> Checked<&mut Job> {
        self.jobs.iter_mut().find(|job| job.id == id).ok_or(ERROR)
    }

    fn reprioritize(&mut self, change: PriorityChange) -> Checked<()> {
        let stale = "This download is no longer pending. Refresh the queue.";
        let mut matches = self.jobs.iter_mut().filter(|job| job.id == change.id);
        let job = matches.next().ok_or(stale)?;
        if matches.next().is_some() || !job.pending() {
            return Err(stale);
        }
        job.priority = change.priority;
        Ok(())
    }

    // The operator selected this exact job at this stage. Refuse an old
    // menu once the worker has claimed the row or sealed its publication.
    fn cancel_one(&mut self, selected: CancelDownload, journal: &Journal) -> Checked<&'static str> {
        let changed = "The download changed. Check its current state before cancelling.";
        let mut matches = self.jobs.iter_mut().filter(|j| j.id == selected.id);
        let job = matches.next().ok_or(changed)?;
        if matches.next().is_some()
            || !job.background
            || job.cancelled
            || job.status != selected.status
            || job.stage.is_some()
        {
            return Err(changed);
        }
        match selected.status.as_str() {
            "queued" => {
                job.update("cancelled", "Cancelled before download.");
                Ok("One waiting download cancelled.")
            }
            "downloading" if journal.claim(WORKER)?.is_none() => {
                // seal and publish both hold the journal lock and reject a
                // cancelled job. Only the worker can confirm its final state.
                job.cancelled = true;
                Ok("Cancellation requested. Check the final download status.")
            }
            _ => Err(changed),
        }
    }

    // Both status and worker selection use this order while holding the
    // journal lock. Stable sorting preserves admission order within a tier.
    fn pending_order(&self) -> Vec<usize> {
        let mut order: Vec<_> = (0..self.jobs.len())
            .filter(|&i| self.jobs[i].pending())
            .collect();
        order.sort_by_key(|&i| self.jobs[i].priority);
        order
    }

    // Called with the queue lock and a live worker lease. A stale watch
    // approval only disqualifies its own *pending* row. In particular it
    // cannot roll back other recovered receipts or starve an independent
    // approval behind it.
    fn take_next(&mut self, changed: &mut bool) -> Option<(Job, FileFilter)> {
        if self.paused {
            return None;
        }
        for next in self.pending_order() {
            let approval = self.approved_files(&self.jobs[next]);
            let job = &mut self.jobs[next];
            *changed = true;
            match approval {
                Ok(files) => {
                    let current = job.clone();
                    job.update("downloading", "Downloading approved image.");
                    return Some((current, files));
                }
                Err(_) => {
                    job.update(
                        "skipped",
                        "Watch approval no longer applies. Review again to download.",
                    );
                }
            }
        }
        None
    }

    fn recover(&mut self) -> bool {
        let mut changed = false;
        for job in &mut self.jobs {
            if job.running() || job.status == "unconfirmed" {
                changed |= job.reconcile();
            }
        }
        changed
    }

    fn status(&self, journal: &Journal, reason: &str) -> Checked<Value> {
        let worker = journal.claim(WORKER)?.is_none();
        let manual = journal.claim(MANUAL)?.is_none();
        let mut positions = [0; MAX_JOBS];
        for (rank, index) in self.pending_order().into_iter().enumerate() {
            positions[index] = rank + 1;
        }
        let jobs = self.jobs.iter().enumerate().rev().map(|(i, j)| {
            let stale = j.running() && !(if j.background { worker } else { manual });
            let (status, reason) = j.visible_status(stale);
            // Report the kind of approval, never the rule ID, page URL or
            // destination. The format is the one approved for the output.
            let channel = if j.rule.is_some() {
                "automatic"
            } else if j.background {
                "queue"
            } else {
                "manual"
            };
            let mut row = json!({
                "id": j.id,
                "channel": channel,
                "format": Format::from_path(&j.request.output).ok().map(Format::extension),
                "priority": j.priority, "position": positions[i],
                "name": j.request.output.file_name().and_then(|s| s.to_str()).unwrap_or("Image"),
                "status": status, "reason": reason,
                "bytes": j.bytes, "width": j.request.width, "height": j.request.height
            });
            if !stale {
                if let Some(sample) = j.progress() {
                    row["progress"] = sample;
                }
            }
            row
        }).collect::<Vec<_>>();
        Ok(
            json!({"status":"ok","reason":reason,"automatic":self.auto_label(),"active":worker || manual,"paused":self.paused,"jobs":jobs}),
        )
    }
}

pub(super) fn observe_transfer(
    journal: &Journal,
    id: &str,
    file: scope::FileIdentity,
    expected: Option<u64>,
) {
    // Progress is optional. A failed sample is never a reason to resend a
    // request, skip a cancellation check or relax the final seal.
    let _ = journal.try_update(|queue| {
        let job = queue.job_mut(id)?;
        job.require_active()?;
        if job.status != "downloading" || job.stage.is_some() {
            return Err(ERROR);
        }
        job.transfer = Some(Transfer {
            file: file.parts(),
            expected,
        });
        Ok(())
    });
}

// Only an earlier verified save in this exact watch and folder can
// suppress a new publication. Compare the digest of the newly verified
// stage to the retained receipt and to fresh bytes outside the queue lock.
pub(super) fn same_watch_copy(
    journal: &Journal,
    job: &Job,
    witness: &Witness,
    stop: &watch::Receiver<()>,
) -> Checked<bool> {
    let rule = job.rule.as_ref().ok_or(ERROR)?;
    let previous = journal.read(|q| {
        q.job(&job.id)?.require_active()?;
        Ok(q.jobs
            .iter()
            .rev()
            .filter(|old| {
                old.id != job.id
                    && old.rule.as_ref() == Some(rule)
                    && old.folder == job.folder
                    && old.verified()
                    && old.bytes == witness.bytes
                    && old.sha256 == witness.sha256
            })
            .cloned()
            .collect::<Vec<_>>())
    })?;
    for saved in previous {
        active(stop)?;
        // The first file might be missing, changed, or replaced under the
        // same name. Preserve the new download if there is no fresh proof.
        if let Ok((_folder, _file)) = saved.checked_publication() {
            return journal.read(|q| {
                q.job(&job.id)?.require_active()?;
                active(stop)?;
                Ok(q.jobs.iter().any(|entry| {
                    entry.id == saved.id
                        && entry.verified()
                        && entry.stage == saved.stage
                        && entry.rule == saved.rule
                        && entry.sha256 == saved.sha256
                }))
            });
        }
    }
    Ok(false)
}

pub(super) fn seal(
    journal: &Journal,
    id: &str,
    stage: scope::FileIdentity,
    witness: &Witness,
) -> Checked<()> {
    journal.write(|queue| {
        let job = queue.job_mut(id)?;
        job.require_active()?;
        job.stage = Some(stage.parts());
        job.bytes = witness.bytes;
        job.sha256.clone_from(&witness.sha256);
        job.update("verifying", "Checking the published image.");
        Ok(())
    })
}

pub(super) fn publish(
    journal: &Journal,
    id: &str,
    stage: &mut scope::StagedFile,
    output: &Path,
    stop: &watch::Receiver<()>,
) -> Checked<()> {
    // Linearize Stop and publication. Leave the persisted seal intact until
    // independent readback has finished, including on an unexpected exit.
    journal.read(|queue| {
        let job = queue.job(id)?;
        job.require_active()?;
        if job.request.output != output
            || job.stage
                != Some(
                    scope::file_identity(&stage.file)
                        .map_err(|_| WRITE)?
                        .parts(),
                )
        {
            return Err(ERROR);
        }
        active(stop)?;
        stage
            .publish(output)
            .map_err(|_| "The image could not be published. Check the destination.")
    })
}

pub(super) fn finish(journal: &Journal, id: &str, result: Checked<Reply>) -> Checked<Reply> {
    let reply = result.unwrap_or_else(Reply::failure);
    journal.write(|queue| {
        let job = queue.job_mut(id)?;
        // Only the live publisher can return this reply after independent
        // readback. A stop that won the journal lock first prevented rename.
        if reply.status == "verified" {
            if job.status != "verifying"
                || job.stage.is_none()
                || job.bytes == 0
                || job.bytes != reply.bytes
                || job.sha256.len() != 64
                || job.sha256 != reply.sha256
            {
                return Err(ERROR);
            }
            job.cancelled = false;
        }
        job.update(reply.status, reply.reason);
        if reply.bytes > 0 {
            job.bytes = reply.bytes;
            job.sha256.clone_from(&reply.sha256);
        }
        Ok(())
    })?;
    Ok(reply)
}

pub(super) fn manual(journal: &Journal, req: Request) -> Checked<(File, Job)> {
    let job = Job::approve(req, false)?;
    let guard = journal.write(|q| {
        let guard = journal
            .claim(MANUAL)?
            .ok_or("Another manual save is busy.")?;
        for old in &mut q.jobs {
            if !old.background && old.running() {
                old.reconcile();
            }
        }
        q.add(job.clone())?;
        Ok(guard)
    })?;
    Ok((guard, job))
}

#[cfg(test)]
mod tests;

fn drain(journal: &Journal) -> Checked<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| ERROR)?;
    let mut lease = None;
    loop {
        let item = journal.edit(|queue| {
            let mut changed = false;
            if lease.is_none() {
                lease = journal.claim(WORKER)?;
                if lease.is_none() {
                    return Ok(Edit::Keep(None));
                }
                for job in &mut queue.jobs {
                    if job.background && job.running() {
                        changed |= job.reconcile();
                    }
                }
            }
            if let Some(item) = queue.take_next(&mut changed) {
                return Ok(Edit::Commit(Some(item)));
            }
            // Relinquish ownership before unlocking the queue, so no enqueue
            // can race the last empty check and strand the newly arrived job.
            drop(lease.take());
            Ok(Edit::when(changed, None))
        })?;
        let Some((job, files)) = item else { break };
        let (_tx, stop) = watch::channel(());
        let reply = runtime.block_on(async {
            let cancellation = async {
                loop {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    if let Err(reason) = journal.read(|q| q.job(&job.id)?.require_active()) {
                        break Err(reason);
                    }
                }
            };
            tokio::select! {
                biased;
                result = cancellation => result,
                _ = tokio::time::sleep(Duration::from_secs(30)) => Err("Image download timed out."),
                result = save(journal, &job, &stop, files) => result
            }
        });
        finish(journal, &job.id, reply)?;
    }
    runtime.shutdown_timeout(Duration::from_millis(100));
    Ok(())
}

fn control(operation: &str) -> Checked<Value> {
    if operation == "media-rank" {
        return subjects::run();
    }
    if operation == "media-forget-vectors" {
        return subjects::clear_cache(&Journal::open()?);
    }
    if operation == "media-thumbnail" {
        let selection: MediaSelection = read_input(io::stdin().lock(), "Invalid preview request.")?;
        let home = std::env::var_os("LOCALAPPDATA").ok_or(ERROR)?;
        let home = Path::new(&home);
        let download = selection.retained(home)?;
        // Release the queue lease while reading and decoding the pinned
        // source. A concurrent eviction invalidates the response.
        let mut frame = crate::batch::shelf::inventory::render_download(&download)
            .map_err(|_| "Cannot verify the saved image.")?;
        if frame["source_width"] != selection.width
            || frame["source_height"] != selection.height
            || selection.retained(home)? != download
        {
            return Err("Refresh the queue and select the image again.");
        }
        frame["id"] = Value::String(selection.id);
        return Ok(frame);
    }
    let journal = Journal::open()?;
    if operation == "auto-filters" {
        return journal.read(|q| q.filters());
    }
    if operation == "auto-update" {
        let edit = read_input(io::stdin().lock(), "Invalid filter update.")?;
        return journal.write(|q| {
            let message = q.edit_filters(edit)?;
            q.status(&journal, &message)
        });
    }
    let add = if operation == "queue-png" {
        Some(Job::approve(read_request(io::stdin().lock())?, true)?)
    } else {
        None
    };
    let rule = if operation == "auto-enable" {
        Some(automatic::rule(io::stdin().lock())?)
    } else {
        None
    };
    let change = if operation == "media-priority" {
        let change: PriorityChange = read_input(io::stdin().lock(), "Invalid priority request.")?;
        if !valid_job_id(&change.id) {
            return Err("Invalid download identifier.");
        }
        Some(change)
    } else {
        None
    };
    let cancellation = if operation == "cancel-media" {
        let selected: CancelDownload =
            read_input(io::stdin().lock(), "Invalid cancellation request.")?;
        if !valid_job_id(&selected.id)
            || !matches!(selected.status.as_str(), "queued" | "downloading")
        {
            return Err("Select one queued or downloading image.");
        }
        Some(selected)
    } else {
        None
    };
    if operation == "media-status" {
        return journal.read(|q| q.status(&journal, "Latest local receipts."));
    }
    journal.edit(|q| {
        let mut changed = true;
        let reason = match operation {
            "queue-png" => {
                q.add(add.ok_or(ERROR)?)?;
                "Image queued."
            }
            "media-priority" => {
                q.reprioritize(change.ok_or(ERROR)?)?;
                "Pending download priority saved."
            }
            "cancel-media" => q.cancel_one(cancellation.ok_or(ERROR)?, &journal)?,
            "pause-media" => {
                changed = !q.paused;
                q.paused = true;
                "Pause applies after the current file."
            }
            "resume-media" => {
                changed = q.paused;
                q.paused = false;
                "Approved jobs can run."
            }
            "auto-enable" => {
                q.disable_automatic();
                q.automatic = rule;
                "Rule saved. Click Watch this page in the Chrome toolbar to start."
            }
            "auto-disable" => {
                q.disable_automatic();
                "Automatic collection disabled."
            }
            "stop-media" => {
                q.disable_automatic();
                q.paused = true;
                for job in &mut q.jobs {
                    if job.status == "queued" {
                        job.update("cancelled", "Cancelled before download.");
                    } else if job.background && job.running() {
                        job.cancelled = true;
                    }
                }
                "Pending entries cancelled. Any completed publication still requires verification."
            }
            "recover-png" => {
                let busy = "A save is active. Check again after it finishes.";
                let _worker = journal.claim(WORKER)?.ok_or(busy)?;
                let _manual = journal.claim(MANUAL)?.ok_or(busy)?;
                changed = q.recover();
                "Checked interrupted saves without downloading or changing files."
            }
            _ => return Err("Unknown media operation."),
        };
        Ok(Edit::when(changed, q.status(&journal, reason)?))
    })
}

fn failed(reason: &'static str) -> Value {
    json!({"status":"failed","reason":reason,"automatic":"Unknown","active":false,"paused":false,"jobs":[]})
}

pub(crate) fn command(operation: &str) -> crate::Result<()> {
    match operation {
        "save-png" => run(),
        "media-rank-session" => subjects::session::run(),
        "run-media" => drain(&Journal::open()?).map_err(Into::into),
        _ => {
            let response = control(operation).unwrap_or_else(failed);
            println!("{}", serde_json::to_string(&response)?);
            Ok(())
        }
    }
}
