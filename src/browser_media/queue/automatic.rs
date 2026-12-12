//! Explicit top-document watch. The extension sees the current page; only
//! Studio chooses an output folder. A page is never a source of file names.
use super::*;
use crate::chrome_heading::{read_frame, write_frame};
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA: &str = "reflexcore.watch.v1";
const BUDGET: usize = 16;
const LIFETIME: u64 = 30 * 60 * 1000;
const REFUSED: &str = "Review the page and enable collection in Studio first.";

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Shape {
    Any,
    Landscape,
    Portrait,
    Square,
}

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Filter {
    min_height: u32,
    shape: Shape,
    max_images: usize,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            min_height: 1,
            shape: Shape::Any,
            max_images: BUDGET,
        }
    }
}

impl Filter {
    fn unrestricted(&self) -> bool {
        *self == Self::default()
    }

    fn fits(self, width: u32) -> bool {
        if !(1..=8192).contains(&width)
            || !(1..=8192).contains(&self.min_height)
            || !(1..=BUDGET).contains(&self.max_images)
        {
            return false;
        }
        // Check the smallest possible qualifying rectangle before arming.
        let height = self.min_height;
        let (w, h) = match self.shape {
            Shape::Any => (width, height),
            Shape::Landscape => (width.max(height + 1), height),
            Shape::Portrait => (width, height.max(width + 1)),
            Shape::Square => (width.max(height), width.max(height)),
        };
        w <= 8192 && h <= 8192 && u64::from(w) * u64::from(h) <= PIXEL_LIMIT
    }

    fn matches(self, width: u32, height: u32) -> bool {
        height >= self.min_height
            && match self.shape {
                Shape::Any => true,
                Shape::Landscape => width > height,
                Shape::Portrait => width < height,
                Shape::Square => width == height,
            }
    }

    fn label(self) -> &'static str {
        match self.shape {
            Shape::Any => "any shape",
            Shape::Landscape => "landscape",
            Shape::Portrait => "portrait",
            Shape::Square => "square",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    origin: String,
    folder: PathBuf,
    extension: String,
    token: String,
    min_width: u32,
    // Keep restrictive rules inside the strict settings object. Older readers
    // must decline the journal rather than silently broaden a user's consent.
    #[serde(default, skip_serializing_if = "Filter::unrestricted")]
    filter: Filter,
    // Chrome has no trusted byte count. Only the download worker can apply this.
    #[serde(default, skip_serializing_if = "FileFilter::unrestricted")]
    files: FileFilter,
    // Input consent is persisted on Rule, outside the older strict settings object.
    #[serde(default, skip_serializing)]
    include_photos: bool,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Rule {
    id: String,
    settings: Settings,
    folder: Identity,
    started: u64,
    seen: Vec<String>,
    session: String,
    #[serde(default)]
    include_photos: bool,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn fresh(sampled: u64) -> bool {
    matches!(now().checked_sub(sampled), Some(0..=5000))
}

fn hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

pub(super) fn rule(reader: impl BufRead) -> Checked<Rule> {
    let mut line = Vec::new();
    reader
        .take(REQUEST_LIMIT as u64 + 1)
        .read_until(b'\n', &mut line)
        .map_err(|_| REFUSED)?;
    if line.len() > REQUEST_LIMIT || line.last() != Some(&b'\n') || line.first() != Some(&b'{') {
        return Err(REFUSED);
    }
    let settings: Settings = serde_json::from_slice(&line).map_err(|_| REFUSED)?;
    let (address, _) = source(&format!("{}/image.png", settings.origin))?;
    if address.origin().ascii_serialization() != settings.origin
        || !hex(&settings.token, 64)
        || settings.extension.len() != 32
        || !settings
            .extension
            .bytes()
            .all(|c| (b'a'..=b'p').contains(&c))
        || !settings.filter.fits(settings.min_width)
        || !settings.files.valid()
    {
        return Err(REFUSED);
    }
    let (parent, _) = destination(&settings.folder.join("image.png"))?;
    Ok(Rule {
        id: task_integrity::run_id(),
        folder: folder_id(&parent)?,
        include_photos: settings.include_photos,
        settings,
        started: now(),
        seen: vec![],
        session: String::new(),
    })
}

impl Rule {
    fn valid(&self) -> bool {
        now()
            .checked_sub(self.started)
            .is_some_and(|age| age < LIFETIME)
            && self.settings.filter.fits(self.settings.min_width)
            && self.settings.files.valid()
            && self.seen.len() < self.settings.filter.max_images
    }
}

impl Queue {
    // Capture the exact rule under the same queue lease as dispatch. The
    // acceptance budget can be spent while approved downloads are still waiting.
    pub(super) fn approved_files(&self, job: &Job) -> Checked<FileFilter> {
        let Some(id) = &job.rule else {
            return Ok(FileFilter::default());
        };
        let rule = self.automatic.as_ref().ok_or(REFUSED)?;
        if &rule.id != id || job.folder != rule.folder || !rule.settings.files.valid() {
            return Err(REFUSED);
        }
        Ok(rule.settings.files)
    }

    pub(super) fn auto_label(&self) -> String {
        match &self.automatic {
            None => "Off".to_owned(),
            Some(r) if !r.valid() => {
                "Expired or complete. Set up a new rule to collect more.".to_owned()
            }
            Some(r) => format!(
                "{} · {} · width ≥ {} px · height ≥ {} px · {}{} · {}/{} accepted · {} min left · {}",
                r.settings.origin,
                if r.include_photos {
                    "PNG, JPEG, WebP"
                } else {
                    "PNG only"
                },
                r.settings.min_width,
                r.settings.filter.min_height,
                r.settings.filter.label(),
                r.settings.files.label(),
                r.seen.len(),
                r.settings.filter.max_images,
                LIFETIME
                    .saturating_sub(now().saturating_sub(r.started))
                    .div_ceil(60000),
                if r.session.is_empty() {
                    "Waiting for Chrome"
                } else {
                    "Page authorized, check Chrome for live status"
                }
            ),
        }
    }

    pub(super) fn disable_automatic(&mut self) {
        self.automatic = None;
        for job in &mut self.jobs {
            if job.rule.is_some() {
                if job.status == "queued" {
                    job.update("cancelled", "Automatic collection disabled.");
                } else if job.running() {
                    job.cancelled = true;
                }
            }
        }
    }

    fn authorize(&mut self, extension: &str, start: &Start) -> Checked<(String, Value)> {
        let rule = self.automatic.as_mut().ok_or(REFUSED)?;
        if self.paused
            || !rule.valid()
            || start.schema != SCHEMA
            || start.operation != "start"
            || start.origin != rule.settings.origin
            || extension != rule.settings.extension
            || !hex(&start.session, 32)
            || !fresh(start.sampled)
            || start.tab > i32::MAX as u32
            || !(32..=36).contains(&start.document.len())
            || !start
                .document
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || b == b'-')
            || !hex(&start.token, 64)
            || rule
                .settings
                .token
                .bytes()
                .zip(start.token.bytes())
                .fold(0u8, |diff, (a, b)| diff | (a ^ b))
                != 0
            || start.session == rule.session
        {
            return Err(REFUSED);
        }
        rule.session.clone_from(&start.session);
        let mut ready = json!({"status":"ready","min_width":rule.settings.min_width,
            "remaining": rule.settings.filter.max_images - rule.seen.len()});
        if !rule.settings.filter.unrestricted() {
            ready["filter"] = json!(rule.settings.filter);
        }
        if rule.include_photos {
            ready["include_photos"] = json!(true);
        }
        Ok((rule.id.clone(), ready))
    }

    fn accept(&mut self, id: &str, start: &Start, image: Image) -> Checked<(&'static str, usize)> {
        let rule = self.automatic.as_mut().ok_or(REFUSED)?;
        let (address, format) = source(&image.url)?;
        if rule.id != id
            || !rule.valid()
            || start.session != rule.session
            || image.schema != SCHEMA
            || image.operation != "png"
            || image.document != start.document
            || image.tab != start.tab
            || image.session != start.session
            || !fresh(image.sampled)
            || address.origin().ascii_serialization() != rule.settings.origin
            || (format != Format::Png && !rule.include_photos)
            || !(rule.settings.min_width..=8192).contains(&image.width)
            || !(1..=8192).contains(&image.height)
            || !rule.settings.filter.matches(image.width, image.height)
            || u64::from(image.width) * u64::from(image.height) > PIXEL_LIMIT
        {
            return Err(REFUSED);
        }
        let left = rule.settings.filter.max_images - rule.seen.len();
        if self.paused {
            return Ok(("paused", left));
        }
        let hash = format!("{:x}", Sha256::digest(image.url.as_bytes()));
        if rule.seen.contains(&hash) {
            return Ok(("duplicate", left));
        }
        let output =
            rule.settings
                .folder
                .join(format!("rc-{}.{}", &hash[..16], format.extension()));
        let mut job = Job::approve(
            Request {
                url: image.url,
                output,
                width: image.width,
                height: image.height,
            },
            true,
        )?;
        if job.folder != rule.folder {
            return Err(TARGET);
        }
        job.rule = Some(rule.id.clone());
        self.add(job)?;
        self.automatic.as_mut().ok_or(REFUSED)?.seen.push(hash);
        Ok(("accepted", left - 1))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    schema: String,
    operation: String,
    origin: String,
    token: String,
    session: String,
    tab: u32,
    document: String,
    sampled: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Image {
    schema: String,
    operation: String,
    session: String,
    tab: u32,
    document: String,
    sampled: u64,
    url: String,
    width: u32,
    height: u32,
}

fn message<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> crate::Result<T> {
    if bytes.first() != Some(&b'{') || bytes.len() > 1024 {
        return Err(REFUSED.into());
    }
    serde_json::from_slice(bytes).map_err(|_| REFUSED.into())
}

fn send(out: &mut impl Write, response: Value) -> crate::Result<()> {
    write_frame(out, &serde_json::to_vec(&response)?)
}

// Use one Native Messaging port per explicit watch. Disconnect ends the
// observation. Queued records retain their normal recovery rules.
pub(crate) fn watch_page(
    extension: &str,
    claim: &[u8],
    input: &mut impl Read,
    output: &mut impl Write,
) -> crate::Result<()> {
    let refused = || json!({"status":"refused","remaining":0});
    let start: Start = message(claim)?;
    let journal = Journal::open()?;
    let Ok((id, ready)) = journal.with(true, |q| q.authorize(extension, &start)) else {
        return send(output, refused());
    };
    send(output, ready)?;
    for _ in 0..64 {
        let Ok(bytes) = read_frame(input) else { break };
        let image: Image = message(&bytes)?;
        let Ok((status, remaining)) = journal.with(true, |q| q.accept(&id, &start, image)) else {
            return send(output, refused());
        };
        send(output, json!({"status":status, "remaining":remaining}))?;
        if status == "accepted" {
            drain(&journal)?;
            send(output, json!({"status":"next","remaining":remaining}))?;
        }
        if remaining == 0 {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn exact_origin_document_revocation_and_rule_budget() {
        let root = std::env::temp_dir().join(format!("rc-rule-{}", task_integrity::run_id()));
        fs::create_dir(&root).unwrap();
        struct Scratch(PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                fs::remove_dir_all(&self.0).unwrap();
            }
        }
        let _owned = Scratch(root.clone());
        let target = root.join("output");
        fs::create_dir(&target).unwrap();
        let origin = "http://127.0.0.1:3086";
        let ext = "a".repeat(32);
        let token = "b".repeat(64);
        let settings = json!({"origin":origin, "folder":target, "extension":ext, "token":token, "min_width":64});
        let config = format!("{settings}\n");
        let mut start = Start {
            schema: SCHEMA.into(),
            operation: "start".into(),
            origin: origin.into(),
            token: token.clone(),
            session: "f".repeat(32),
            tab: 4,
            document: "d".repeat(32),
            sampled: now(),
        };
        let mut queue = Queue::default();
        assert!(queue.authorize(&ext, &start).is_err());
        queue.automatic = Some(rule(config.as_bytes()).unwrap());
        assert!(queue.authorize(&"p".repeat(32), &start).is_err());
        start.token = "0".repeat(64);
        assert!(queue.authorize(&ext, &start).is_err());
        start.token = token;
        let (id, ready) = queue.authorize(&ext, &start).unwrap();
        assert!(ready.get("include_photos").is_none());
        assert!(queue.authorize(&ext, &start).is_err());
        let image = |n| Image {
            schema: SCHEMA.into(),
            operation: "png".into(),
            document: "d".repeat(32),
            tab: 4,
            session: "f".repeat(32),
            sampled: now(),
            url: format!("{origin}/{n}.png"),
            width: 64,
            height: 32,
        };
        for bad in [
            Image {
                document: "8".repeat(32),
                ..image(0)
            },
            Image { tab: 9, ..image(0) },
            Image {
                session: "a".repeat(32),
                ..image(0)
            },
            Image {
                sampled: now() - 6000,
                ..image(0)
            },
            Image {
                sampled: now() + 6000,
                ..image(0)
            },
            Image {
                width: 63,
                ..image(0)
            },
            Image {
                url: "http://127.0.0.1:4096/0.png".into(),
                ..image(0)
            },
            Image {
                url: format!("{origin}/unapproved.jpeg"),
                ..image(0)
            },
        ] {
            assert!(queue.accept(&id, &start, bad).is_err());
        }
        queue.paused = true;
        assert_eq!(queue.accept(&id, &start, image(0)).unwrap().0, "paused");
        queue.paused = false;
        fs::rename(&target, root.join("old")).unwrap();
        fs::create_dir(&target).unwrap();
        assert!(queue.accept(&id, &start, image(0)).is_err());
        fs::remove_dir(&target).unwrap();
        fs::rename(root.join("old"), &target).unwrap();
        assert!(queue.jobs.is_empty());
        for n in 0..BUDGET {
            assert_eq!(
                queue.accept(&id, &start, image(n)).unwrap(),
                ("accepted", BUDGET - 1 - n)
            );
            if n == 0 {
                assert_eq!(queue.accept(&id, &start, image(n)).unwrap().0, "duplicate");
            }
        }
        assert!(queue.accept(&id, &start, image(BUDGET)).is_err());
        assert_eq!(queue.jobs.len(), BUDGET);
        queue.disable_automatic();
        assert!(queue
            .jobs
            .iter()
            .all(|job| job.status == "cancelled" && job.request.url.is_empty()));
        queue.automatic = Some(rule(config.as_bytes()).unwrap());
        assert!(queue.accept(&id, &start, image(0)).is_err());
        let mut upgraded = settings;
        upgraded["include_photos"] = json!(true);
        queue.automatic = Some(rule(format!("{upgraded}\n").as_bytes()).unwrap());
        let serialized = serde_json::to_value(&queue).unwrap();
        assert!(serialized["automatic"]["settings"]
            .get("include_photos")
            .is_none());
        let mut reopened: Queue = serde_json::from_value(serialized.clone()).unwrap();
        let (id, ready) = reopened.authorize(&ext, &start).unwrap();
        assert_eq!(ready["include_photos"], true);
        for (src, suffix) in [("JPG", "jpg"), ("jpeg", "jpg"), ("WebP", "webp")] {
            let url = format!("{origin}/sample.{src}");
            assert_eq!(
                reopened
                    .accept(&id, &start, Image { url, ..image(0) })
                    .unwrap()
                    .0,
                "accepted"
            );
            assert_eq!(
                reopened
                    .jobs
                    .last()
                    .unwrap()
                    .request
                    .output
                    .extension()
                    .unwrap(),
                suffix
            );
        }
        assert!(serialized["automatic"]["settings"].get("filter").is_none());
        let mut old = serialized;
        old["automatic"]
            .as_object_mut()
            .unwrap()
            .remove("include_photos");
        let old: Queue = serde_json::from_value(old).unwrap();
        assert!(!old.automatic.unwrap().include_photos);

        for filter in [
            json!({"min_height":0, "shape":"any", "max_images":1}),
            json!({"min_height":1, "shape":"wide", "max_images":1}),
            json!({"min_height":1, "shape":"any", "max_images":0}),
            json!({"min_height":1, "shape":"any", "max_images":17}),
            json!({"min_height":4000, "shape":"landscape", "max_images":2}),
            json!({"min_height":1, "shape":"portrait", "max_images":1, "unrecognized":true}),
            json!({"min_height":1}),
        ] {
            upgraded["filter"] = filter;
            assert!(rule(format!("{upgraded}\n").as_bytes()).is_err());
        }
        upgraded["filter"] = json!({"min_height":32, "shape":"landscape", "max_images":1});
        for invalid in [
            json!({"min":0,"max":1}),
            json!({"min":2,"max":1}),
            json!({"min":1,"max":BYTE_LIMIT+1}),
            json!({"min":1}),
            json!({"min":1,"max":2,"unknown":true}),
            json!(null),
        ] {
            upgraded["files"] = invalid;
            assert!(rule(format!("{upgraded}\n").as_bytes()).is_err());
        }
        upgraded["files"] = json!({"min":500000,"max":1000000,"skip_identical":true});
        let mut limited = Queue::default();
        limited.automatic = Some(rule(format!("{upgraded}\n").as_bytes()).unwrap());
        let (limited_id, ready) = limited.authorize(&ext, &start).unwrap();
        assert_eq!(ready["filter"], upgraded["filter"]);
        assert_eq!(ready["remaining"], 1);
        for height in [31, 64, 65] {
            assert!(limited
                .accept(&limited_id, &start, Image { height, ..image(0) })
                .is_err());
        }
        assert!(limited.jobs.is_empty());
        assert_eq!(
            limited.accept(&limited_id, &start, image(0)).unwrap(),
            ("accepted", 0)
        );
        let mut saved: Queue =
            serde_json::from_value(serde_json::to_value(limited).unwrap()).unwrap();
        assert!(saved.accept(&limited_id, &start, image(1)).is_err());
        assert_eq!(saved.jobs.len(), 1);
        let range = saved.approved_files(&saved.jobs[0]).unwrap();
        assert!(range.skip_identical);
        assert_eq!(range.check(499999), Err(BELOW_MINIMUM));
        assert_eq!(range.check(500000), Ok(()));
        assert_eq!(range.check(1000000), Ok(()));
        assert_eq!(range.check(1000001), Err(ABOVE_MAXIMUM));
        let mut stale = saved.jobs[0].clone();
        stale.rule = Some("gone".into());
        assert!(saved.approved_files(&stale).is_err());
        saved.disable_automatic();
        assert_eq!(saved.jobs[0].status, "cancelled");
        assert!(saved.approved_files(&saved.jobs[0]).is_err());
        assert_eq!(fs::read_dir(target).unwrap().count(), 0);
    }

    #[test]
    fn image_shape_and_pixel_boundaries() {
        let mut filter = Filter::default();
        filter.shape = Shape::Portrait;
        assert!(filter.matches(20, 21));
        assert!(!filter.matches(20, 20));
        assert!(!filter.fits(8192));
        filter.shape = Shape::Square;
        assert!(filter.matches(20, 20));
        assert!(!filter.matches(21, 20));
        assert!(filter.fits(2828));
        assert!(!filter.fits(2829));
        filter.shape = Shape::Any;
        filter.min_height = 2000;
        assert!(filter.fits(4000));
        assert!(!filter.fits(4001));
    }
}
