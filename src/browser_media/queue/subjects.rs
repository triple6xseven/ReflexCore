//! Explicit, bounded subject ranking of verified downloads. No paths or
//! URLs on the wire and no publication, deletion or authority from a score.
use super::*;
use std::time::Instant;

use crate::vision::clip as model;
pub(super) mod session;

const INVALID_SEARCH: &str = "Select up to 16 different verified images and enter a subject.";
const STALE: &str = "The selected receipts changed. Refresh the queue before matching.";
const BUSY: &str = "Subject matching is already in use. Try again when it finishes.";
const CAPACITY: usize = 16;
const CACHE_ERROR: &str = "The saved vectors could not be verified. No cache was cleared.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    ids: Vec<String>,
    include: String,
    exclude: Option<String>,
    minimum: i32,
    remember: bool,
}

impl Search {
    fn validate(&self) -> Checked<()> {
        if self.ids.is_empty()
            || self.ids.len() > CAPACITY
            || self
                .ids
                .iter()
                .enumerate()
                .any(|(i, id)| !valid_job_id(id) || self.ids[..i].contains(id))
            || !(200..=400).contains(&self.minimum)
            || [Some(&self.include), self.exclude.as_ref()]
                .into_iter()
                .flatten()
                .any(|text| {
                    text.trim().is_empty()
                        || text.chars().count() > 96
                        || text.chars().any(char::is_control)
                })
        {
            return Err(INVALID_SEARCH);
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CachedImage {
    sha256: String,
    embedding: Vec<f32>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Cache {
    version: String,
    images: Vec<CachedImage>,
}

impl Cache {
    fn empty() -> Self {
        Self {
            version: model::VERSION.to_string(),
            images: Vec::new(),
        }
    }

    fn valid(&self) -> bool {
        self.version == model::VERSION
            && self.images.len() <= MAX_JOBS
            && self.images.iter().enumerate().all(|(i, e)| {
                e.sha256.len() == 64
                    && e.sha256.bytes().all(|b| b.is_ascii_hexdigit())
                    && model::unit(&e.embedding)
                    && !self.images[..i].iter().any(|p| p.sha256 == e.sha256)
            })
    }

    fn reuse(&mut self, digest: &str) -> bool {
        let Some(position) = self.images.iter().position(|r| r.sha256 == digest) else {
            return false;
        };
        // Move a hit to the back so filling a full cache cannot evict
        // a digest still in use by this bounded group.
        self.images[position..].rotate_left(1);
        true
    }

    fn insert(&mut self, digest: &str, embedding: Vec<f32>) {
        if self.images.len() >= MAX_JOBS {
            self.images.remove(0);
        }
        self.images.push(CachedImage {
            sha256: digest.to_string(),
            embedding,
        });
    }
}

pub(super) fn clear_cache(journal: &Journal) -> Checked<Value> {
    let _lease = journal.claim("subjects.lock")?.ok_or(BUSY)?;
    let saved = journal.subject_cache::<Cache>().map_err(|_| CACHE_ERROR)?;
    if let Some(cache) = saved {
        if !cache.valid() {
            return Err(CACHE_ERROR);
        }
        if !cache.images.is_empty() {
            journal.save_subject_cache(&Cache::empty(), true, None)?;
            let checked = journal.subject_cache::<Cache>()?.ok_or(ERROR)?;
            if !checked.valid() || !checked.images.is_empty() {
                return Err(ERROR);
            }
        }
    }
    Ok(json!({"status":"cleared","version":model::VERSION}))
}

fn selected(journal: &Journal, ids: &[String]) -> Checked<Vec<Job>> {
    journal.with(false, |queue| {
        ids.iter()
            .map(|id| {
                let mut jobs = queue.jobs.iter().filter(|j| j.id == *id);
                let job = jobs.next().ok_or(STALE)?;
                if jobs.next().is_some()
                    || !job.verified()
                    || job.sha256.len() != 64
                    || job.stage.is_none()
                    || !(1..=BYTE_LIMIT).contains(&job.bytes)
                {
                    return Err(STALE);
                }
                Ok(job.clone())
            })
            .collect()
    })
}

fn ensure_current(journal: &Journal, ids: &[String], previous: &[Job]) -> Checked<()> {
    let fresh = selected(journal, ids)?;
    for (a, b) in previous.iter().zip(fresh) {
        if a.folder != b.folder
            || a.request.output != b.request.output
            || a.stage != b.stage
            || a.bytes != b.bytes
            || a.sha256 != b.sha256
            || a.request.width != b.request.width
            || a.request.height != b.request.height
        {
            return Err(STALE);
        }
    }
    Ok(())
}

#[derive(Serialize)]
struct Match {
    id: String,
    score: i32,
    against: Option<i32>,
    keep: bool,
}

fn millionths(score: f32) -> i32 {
    (score * 1_000_000.).round() as i32
}

#[derive(Default)]
struct Ranker {
    model: Option<model::Package>,
    retain: bool,
    query_hit: bool,
}

impl Ranker {
    fn rank(&mut self, request: Search, stop: &watch::Receiver<()>) -> Checked<Value> {
        request.validate()?;
        active(stop)?;
        let journal = &Journal::open()?;
        let start = Instant::now();
        let _lease = journal.claim("subjects.lock")?.ok_or(BUSY)?;
        let jobs = selected(journal, &request.ids)?;
        active(stop)?;
        if let Some(package) = self.model.as_ref() {
            package.recheck()?;
        } else {
            self.model = Some(model::Package::open(|| active(stop))?);
        }
        active(stop)?;
        let package = self.model.as_mut().ok_or(ERROR)?;
        self.retain = self.retain && session::can_retain();
        let (query, reused_text) = package.queries(
            &request.include,
            request.exclude.as_deref(),
            self.retain,
            || active(stop),
        )?;
        self.query_hit = reused_text;
        let text_ms = start.elapsed().as_millis();
        active(stop)?;
        let previous = if request.remember {
            journal
                .subject_cache::<Cache>()
                .ok()
                .filter(|value| value.as_ref().is_none_or(Cache::valid))
        } else {
            None
        };
        // An unknown or damaged cache may be ignored, never replaced.
        let can_save = previous.is_some();
        let replacing = matches!(previous, Some(Some(_)));
        let mut cache = previous.flatten().unwrap_or_else(Cache::empty);

        let mut pins = Vec::new();
        let mut rows = Vec::new();
        let mut unavailable = Vec::new();
        let mut encoded = 0;
        for job in &jobs {
            active(stop)?;
            let Ok((parent, mut file)) = job.publication_while(|| active(stop)) else {
                active(stop)?;
                unavailable.push(&job.id);
                continue;
            };
            // A digest hit is valid only after the actual retained file has
            // been reopened and rehashed under its exact identity.
            if !cache.reuse(&job.sha256) {
                let mut data = Vec::with_capacity(job.bytes as usize);
                if file.read_to_end(&mut data).is_err() || data.len() != job.bytes as usize {
                    unavailable.push(&job.id);
                    continue;
                }
                active(stop)?;
                let ext = Format::from_path(&job.request.output)?.extension();
                let Ok(pixels) = crate::batch::shelf::inventory::subject_pixels(
                    ext,
                    data,
                    job.request.width,
                    job.request.height,
                ) else {
                    unavailable.push(&job.id);
                    continue;
                };
                active(stop)?;
                if self.retain && !session::can_retain() {
                    self.retain = false;
                    package.release_text();
                }
                let vector = package.image(&pixels, || active(stop))?;
                active(stop)?;
                encoded += 1;
                cache.insert(&job.sha256, vector);
            }
            let (score, against) = query.score(&cache.images.last().ok_or(ERROR)?.embedding);
            let score = millionths(score);
            let against = against.map(millionths);
            rows.push(Match {
                id: job.id.clone(),
                score,
                against,
                keep: score >= request.minimum * 1000 && against.is_none_or(|a| score > a),
            });
            pins.push((parent, file));
        }
        package.recheck()?;
        active(stop)?;
        ensure_current(journal, &request.ids, &jobs)?;
        rows.sort_by(|a, b| b.score.cmp(&a.score));
        let reused = rows.len() - encoded;
        active(stop)?;
        let remembered = can_save
            && !rows.is_empty()
            && (encoded == 0
                || journal
                    .save_subject_cache(&cache, replacing, Some(stop))
                    .is_ok());
        // A refinement can use the saved vectors. Keep the text encoder
        // warm, and reacquire the image graph only on a cache miss.
        if self.retain && remembered {
            package.release_visual();
        }
        active(stop)?;
        Ok(
            json!({"status":"ok","version":model::VERSION,"rows":rows,"unavailable":unavailable,
        "encoded":encoded,"reused":reused,"remembered":remembered,
        "text_ms":text_ms,"elapsed_ms":start.elapsed().as_millis()}),
        )
    }
}

// Only the dedicated ranking process owns this deadline. A synchronous
// WinML call may never reach the next cooperative cancellation check.
fn owner_gone(signal: watch::Sender<()>, done: std::sync::mpsc::Receiver<()>) {
    if signal.send(()).is_ok()
        && matches!(
            done.recv_timeout(Duration::from_secs(5)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        )
    {
        std::process::exit(124);
    }
}

pub(super) fn run() -> Checked<Value> {
    let request = read_input(io::stdin().lock(), INVALID_SEARCH)?;
    let (signal, stop) = watch::channel(());
    let (finished, done) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("subject-owner".into())
        .spawn(move || {
            let _ = io::stdin().lock().read(&mut [0u8; 1]);
            owner_gone(signal, done);
        })
        .map_err(|_| ERROR)?;
    let result = Ranker::default().rank(request, &stop);
    drop(finished);
    result.map_err(|error| {
        if error == CANCEL {
            "Image matching cancelled."
        } else {
            error
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_rank_exits_after_owner_loss() {
        const CHILD: &str = "REFLEX_SUBJECT_HELD_FIXTURE";
        if std::env::var_os(CHILD).is_some() {
            let (signal, _owner) = watch::channel(());
            let (_busy, done) = std::sync::mpsc::channel();
            owner_gone(signal, done);
            panic!("held worker survived its deadline");
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "browser_media::queue::subjects::tests::held_rank_exits_after_owner_loss",
            ])
            .env(CHILD, "1")
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(124));
    }

    #[test]
    fn query_is_bounded_and_cannot_supply_a_path_or_repeat_a_job() {
        let id = "b".repeat(56);
        let input = json!({"ids":[id], "include":"роза", "minimum":270, "remember":false});
        let request = |change: Value| {
            let mut item = input.clone();
            for (name, value) in change.as_object().unwrap() {
                item[name] = value.clone();
            }
            serde_json::from_value::<Search>(item).is_ok_and(|s| s.validate().is_ok())
        };
        assert!(request(json!({})));
        for bad in [
            json!({"output":"C:\\unapproved.png"}),
            json!({"ids":[]}),
            json!({"ids":[id, id]}),
            json!({"ids":["x"]}),
            json!({"ids":(0..17).map(|i|format!("{i:056x}")).collect::<Vec<_>>()}),
            json!({"minimum":199}),
            json!({"minimum":401}),
            json!({"exclude":"\n"}),
            json!({"include":" "}),
            json!({"include":"a".repeat(97)}),
        ] {
            assert!(!request(bad));
        }
    }

    #[test]
    fn cache_scopes_normalized_vectors_and_retains_recent_duplicates() {
        let unit = || {
            let mut v = vec![0.; 512];
            v[10] = 1.;
            v
        };
        let mut c = Cache::empty();
        for i in 0..MAX_JOBS {
            c.insert(&format!("{i:064x}"), unit());
        }
        let first = "0".repeat(64);
        assert!(c.reuse(&first));
        c.insert(&"a".repeat(64), unit());
        assert!(c.reuse(&first));
        assert!(!c.reuse(&format!("{:064x}", 1)));
        assert!(c.valid());
        assert_eq!(c.images.len(), MAX_JOBS);
        c.version.push('x');
        assert!(!c.valid());
        c.version.pop();
        c.images[0].embedding[3] = f32::NAN;
        assert!(!c.valid());
        c.images[0].embedding = unit();
        c.images[0].sha256 = first;
        assert!(!c.valid());
    }
}
