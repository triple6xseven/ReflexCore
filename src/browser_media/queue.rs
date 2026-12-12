//! Durable, single-consumer PNG queue. A manual save has its own ownership
//! lease and never becomes background work, even after a crash.
use super::*;
use journal::{Journal, ERROR};
use serde_json::{json, Value};

pub(crate) mod automatic;

const MANUAL: &str = "manual.lock";
const WORKER: &str = "worker.lock";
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

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Job {
    pub id: String,
    pub request: Request,
    folder: Identity,
    background: bool,
    cancelled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rule: Option<String>,
    status: String,
    reason: String,
    stage: Option<Identity>,
    bytes: u64,
    sha256: String,
}

fn folder_id(folder: &scope::Directory) -> Checked<Identity> {
    let dir = folder.index_handle().map_err(|_| TARGET)?;
    Ok(scope::object_identity(dir).map_err(|_| TARGET)?.parts())
}

impl Job {
    fn approve(mut request: Request, background: bool) -> Checked<Self> {
        source(&request.url)?;
        let (folder, output) = destination(&request.output)?;
        request.output = output;
        Ok(Self {
            id: task_integrity::run_id(),
            request,
            folder: folder_id(&folder)?,
            background,
            cancelled: false,
            rule: None,
            status: if background { "queued" } else { "downloading" }.into(),
            reason: String::new(),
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

    fn update(&mut self, status: &str, reason: &str) {
        self.status = status.into();
        self.reason = reason.into();
        if status != "queued" {
            self.request.url.clear();
        }
    }

    fn require_active(&self) -> Checked<()> {
        if self.cancelled || !self.running() {
            Err(CANCEL)
        } else {
            Ok(())
        }
    }

    fn matches_publication(&self) -> Checked<()> {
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
        let file = witness.verify_file(reader, id)?;
        let (_tx, stop) = watch::channel(());
        check_png(
            BufReader::new(file),
            self.request.width,
            self.request.height,
            &stop,
        )
    }

    fn reconcile(&mut self) {
        if self.stage.is_none() {
            self.update(
                "interrupted",
                "Stopped before publication. Review again to retry.",
            );
        } else if self.matches_publication().is_ok() {
            self.update(
                "verified",
                "Recovered by checking the published PNG. No new download.",
            );
        } else {
            self.update(
                "unconfirmed",
                "Check the destination before retrying. Nothing was replayed.",
            );
        }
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
                .position(|j| {
                    matches!(
                        j.status.as_str(),
                        "verified" | "duplicate" | "failed" | "cancelled" | "interrupted"
                    )
                })
                .ok_or("Media history is full. Check interrupted saves or finish queued files.")?;
            self.jobs.remove(at);
        }
        if !job.background {
            job.request.url.clear();
        }
        self.jobs.push(job);
        Ok(())
    }

    fn job(&mut self, id: &str) -> Checked<&mut Job> {
        self.jobs.iter_mut().find(|job| job.id == id).ok_or(ERROR)
    }

    fn recover(&mut self) {
        for job in &mut self.jobs {
            if job.running() || job.status == "unconfirmed" {
                job.reconcile();
            }
        }
    }

    fn status(&self, journal: &Journal, reason: &str) -> Checked<Value> {
        let worker = journal.claim(WORKER)?.is_none();
        let manual = journal.claim(MANUAL)?.is_none();
        let jobs = self.jobs.iter().rev().map(|j| {
            let stale = j.running() && !(if j.background { worker } else { manual });
            json!({
                "id": j.id,
                "name": j.request.output.file_name().and_then(|s| s.to_str()).unwrap_or("PNG"),
                "status": if stale { "interrupted" } else { j.status.as_str() },
                "reason": if stale { "Use Check interrupted to verify the result." } else { j.reason.as_str() },
                "bytes": j.bytes, "width": j.request.width, "height": j.request.height
            })
        }).collect::<Vec<_>>();
        Ok(
            json!({"status":"ok","reason":reason,"automatic":self.auto_label(),"active":worker || manual,"paused":self.paused,"jobs":jobs}),
        )
    }
}

pub(super) fn seal(
    journal: &Journal,
    id: &str,
    stage: scope::FileIdentity,
    witness: &Witness,
) -> Checked<()> {
    journal.with(true, |queue| {
        let job = queue.job(id)?;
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
    journal.with(false, |queue| {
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
            .map_err(|_| "The PNG could not be published. Check the destination.")
    })
}

pub(super) fn finish(journal: &Journal, id: &str, result: Checked<Reply>) -> Checked<Reply> {
    let reply = result.unwrap_or_else(Reply::failure);
    journal.with(true, |queue| {
        let job = queue.job(id)?;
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
    let guard = journal.with(true, |q| {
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
        let item = journal.with(true, |queue| {
            if lease.is_none() {
                lease = journal.claim(WORKER)?;
                if lease.is_none() {
                    return Ok(None);
                }
                for job in &mut queue.jobs {
                    if job.background && job.running() {
                        job.reconcile();
                    }
                }
            }
            if !queue.paused {
                if let Some(job) = queue.jobs.iter_mut().find(|j| j.status == "queued") {
                    let current = job.clone();
                    job.update("downloading", "Downloading approved PNG.");
                    return Ok(Some(current));
                }
            }
            // Relinquish ownership before unlocking the queue, so no enqueue
            // can race the last empty check and strand the newly arrived job.
            drop(lease.take());
            Ok(None)
        })?;
        let Some(job) = item else { break };
        let (_tx, stop) = watch::channel(());
        let reply = runtime.block_on(async {
            let cancellation = async {
                loop {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    if let Err(reason) = journal.with(false, |q| q.job(&job.id)?.require_active()) {
                        break Err(reason);
                    }
                }
            };
            tokio::select! {
                biased;
                result = cancellation => result,
                _ = tokio::time::sleep(Duration::from_secs(30)) => Err("Image download timed out."),
                result = save(journal, &job, &stop) => result
            }
        });
        finish(journal, &job.id, reply)?;
    }
    runtime.shutdown_timeout(Duration::from_millis(100));
    Ok(())
}

fn control(operation: &str) -> Checked<Value> {
    let journal = Journal::open()?;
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
    journal.with(operation != "media-status", |q| {
        let reason = match operation {
            "queue-png" => {
                q.add(add.ok_or(ERROR)?)?;
                "PNG queued."
            }
            "pause-media" => {
                q.paused = true;
                "Pause applies after the current file."
            }
            "resume-media" => {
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
                q.recover();
                "Checked interrupted saves without downloading or changing files."
            }
            "media-status" => "Latest local receipts.",
            _ => return Err("Unknown media operation."),
        };
        q.status(&journal, reason)
    })
}

pub(crate) fn command(operation: &str) -> crate::Result<()> {
    match operation {
        "save-png" => run(),
        "run-media" => drain(&Journal::open()?).map_err(Into::into),
        _ => {
            let response = control(operation).unwrap_or_else(|reason|
                json!({"status":"failed","reason":reason,"automatic":"Unknown","active":false,"paused":false,"jobs":[]}));
            println!("{}", serde_json::to_string(&response)?);
            Ok(())
        }
    }
}
