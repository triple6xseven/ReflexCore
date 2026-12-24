//! Bounded, opt-in loopback transport shared by native model clients.
pub(crate) mod managed;
use reqwest::{Client, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WireStatus {
    Ok,
    Unavailable,
    Timeout,
    Oversize,
    ModelNotLocal,
}

#[derive(Deserialize)]
pub(crate) struct ModelMetadata {
    pub digest: String,
    pub quantization: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Wire {
    pub status: WireStatus,
    pub sent: bool,
    pub metadata: Option<ModelMetadata>,
    pub reply: Option<String>,
    pub request_ms: Option<u64>,
    pub header_ms: Option<u64>,
    pub response_bytes: usize,
}

pub(crate) enum Interrupted {
    Cancelled,
    Timeout,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Submission {
    #[default]
    NotAttempted,
    Unknown,
    AttemptUnconfirmed,
    EndpointResponded,
    CompletionReported,
}

impl Submission {
    pub(crate) fn release_proven(self) -> bool {
        matches!(self, Self::NotAttempted | Self::CompletionReported)
    }
}

#[derive(Deserialize)]
struct Terminal {
    model: String,
    done: bool,
}

pub(crate) fn terminal_reply(body: &str, model: &str) -> bool {
    serde_json::from_str::<Terminal>(body)
        .is_ok_and(|terminal| terminal.done && terminal.model == model)
}

/// A Windows share-deny handle serializes cooperating clients for a loopback port.
pub(crate) fn lease(port: u16) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    let base = std::env::var_os("LOCALAPPDATA").ok_or(std::io::ErrorKind::NotFound)?;
    let dir = std::path::PathBuf::from(base)
        .join("ReflexCore")
        .join("provider-leases");
    std::fs::create_dir_all(&dir)?;
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        .open(dir.join(format!("ollama-{port}.lock")))
}

async fn bounded(mut response: Response, max: usize) -> Result<String, WireStatus> {
    if response.status() != StatusCode::OK {
        return Err(WireStatus::Unavailable);
    }
    if response
        .content_length()
        .is_some_and(|len| len > max as u64)
    {
        return Err(WireStatus::Oversize);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| WireStatus::Unavailable)?
    {
        if chunk.len() > max - bytes.len() {
            return Err(WireStatus::Oversize);
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|_| WireStatus::Unavailable)
}

/// Retain the exact fields used by the local-model admission predicates, while
/// parsing every discarded JSON value through the same deserialize_any route
/// as Value. In particular, do not use IgnoredAny (it can bypass number and
/// nesting validation). Duplicate keys still overwrite earlier ones.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Projection {
    Catalog,
    Models,
    Entry,
    Details,
    Request,
    Full,
    Discard,
}

#[derive(Deserialize)]
#[serde(transparent)]
struct ProjectedKey<'a>(#[serde(borrow)] std::borrow::Cow<'a, str>);

impl Projection {
    fn field(self, key: &str) -> Self {
        match (self, key) {
            (Self::Catalog, "models") => Self::Models,
            (Self::Entry, "details") => Self::Details,
            (Self::Entry, "name" | "digest" | "remote_host" | "remote_model" | "capabilities")
            | (Self::Details, "format" | "quantization_level")
            | (Self::Request, "model") => Self::Full,
            _ => Self::Discard,
        }
    }

    fn parse(self, raw: &str) -> serde_json::Result<Value> {
        use serde::de::DeserializeSeed;
        let mut deserializer = serde_json::Deserializer::from_str(raw);
        let value = self.deserialize(&mut deserializer)?;
        deserializer.end()?;
        Ok(value)
    }
}

impl<'de> serde::de::DeserializeSeed<'de> for Projection {
    type Value = Value;

    fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        if self == Self::Full {
            Value::deserialize(deserializer)
        } else {
            deserializer.deserialize_any(self)
        }
    }
}

impl<'de> serde::de::Visitor<'de> for Projection {
    type Value = Value;

    fn expecting(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("JSON value")
    }

    fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_str<E: serde::de::Error>(self, _: &str) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_unit<E: serde::de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        if self == Self::Models {
            let mut rows = Vec::new();
            while let Some(row) = seq.next_element_seed(Self::Entry)? {
                rows.push(row);
            }
            Ok(Value::Array(rows))
        } else {
            while seq.next_element_seed(Self::Discard)?.is_some() {}
            Ok(Value::Null)
        }
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        if matches!(
            self,
            Self::Catalog | Self::Entry | Self::Details | Self::Request
        ) {
            let mut fields = serde_json::Map::new();
            while let Some(ProjectedKey(key)) = map.next_key()? {
                let projection = self.field(&key);
                let value = map.next_value_seed(projection)?;
                if projection != Self::Discard {
                    fields.insert(key.into_owned(), value);
                }
            }
            Ok(Value::Object(fields))
        } else {
            while map.next_key::<ProjectedKey<'_>>()?.is_some() {
                map.next_value_seed(Self::Discard)?;
            }
            Ok(Value::Null)
        }
    }
}

fn identity(raw: &str, name: &str) -> Option<ModelMetadata> {
    let json = Projection::Catalog.parse(raw).ok()?;
    let mut entries = json["models"]
        .as_array()?
        .iter()
        .filter(|v| v["name"].as_str() == Some(name));
    let entry = entries.next()?;
    let digest = entry["digest"].as_str()?;
    if entries.next().is_some()
        || digest.len() != 64
        || !digest
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        || entry["details"]["format"] != "gguf"
        || !entry["remote_host"].is_null()
        || !entry["remote_model"].is_null()
        || (!entry["capabilities"].is_null()
            && !entry["capabilities"]
                .as_array()?
                .iter()
                .any(|c| c == "completion"))
    {
        return None;
    }
    let quantization = entry["details"]["quantization_level"]
        .as_str()
        .filter(|q| {
            !q.is_empty()
                && q.len() <= 24
                && q.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        })
        .map(str::to_owned);
    Some(ModelMetadata {
        digest: digest.to_owned(),
        quantization,
    })
}

async fn exchange(
    body: &str,
    port: u16,
    result: &mut Wire,
    submission: &std::cell::Cell<Submission>,
    cancelled: impl Fn() -> bool,
) -> Result<(), WireStatus> {
    if body.len() > 4096 {
        return Err(WireStatus::Oversize);
    }
    let packet = Projection::Request
        .parse(body)
        .map_err(|_| WireStatus::Unavailable)?;
    let model = packet["model"].as_str().ok_or(WireStatus::Unavailable)?;
    let client = Client::builder()
        .http1_only()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .build()
        .map_err(|_| WireStatus::Unavailable)?;
    let base = format!("http://127.0.0.1:{port}");
    let tags = client
        .get(format!("{base}/api/tags"))
        .send()
        .await
        .map_err(|_| WireStatus::Unavailable)?;
    result.metadata =
        Some(identity(&bounded(tags, 32768).await?, model).ok_or(WireStatus::ModelNotLocal)?);
    // The catalog read can outlive a reviewed observation or its owner.
    // Check once more before the very first possible POST.
    if cancelled() {
        return Err(WireStatus::Unavailable);
    }
    let start = Instant::now();
    result.sent = true;
    submission.set(Submission::AttemptUnconfirmed);
    let reply = client
        .post(format!("{base}/api/generate"))
        .header("Content-Type", "application/json")
        .body(body.to_owned())
        .send()
        .await
        .map_err(|_| WireStatus::Unavailable)?;
    result.header_ms = Some(start.elapsed().as_millis() as u64);
    submission.set(Submission::EndpointResponded);
    let text = bounded(reply, 8192).await?;
    result.request_ms = Some(start.elapsed().as_millis() as u64);
    result.response_bytes = text.len();
    // This witness belongs to this one transport exchange. Record it before an
    // interrupt can withhold the semantic result from the caller.
    if terminal_reply(&text, model) {
        submission.set(Submission::CompletionReported);
    }
    result.reply = Some(text);
    Ok(())
}

pub(crate) fn generate(
    body: &str,
    port: u16,
    deadline: Instant,
    cancelled: impl Fn(Submission) -> bool,
    submission: &mut Submission,
) -> Result<Wire, Interrupted> {
    let mut result = Wire {
        status: WireStatus::Unavailable,
        sent: false,
        metadata: None,
        reply: None,
        request_ms: None,
        header_ms: None,
        response_bytes: 0,
    };
    if cancelled(*submission) {
        return Err(Interrupted::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(Interrupted::Timeout);
    }
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return Ok(result);
    };
    let observed = std::cell::Cell::new(*submission);
    let status = runtime.block_on(async {
        let should_interrupt = || cancelled(observed.get());
        let operation = exchange(body, port, &mut result, &observed, || {
            Instant::now() >= deadline || should_interrupt()
        });
        tokio::pin!(operation);
        loop {
            tokio::select! {
                biased;
                _ = tokio::time::sleep_until(deadline.into()) => return Err(Interrupted::Timeout),
                done = &mut operation => return Ok(done.err().unwrap_or(WireStatus::Ok)),
                _ = tokio::time::sleep(Duration::from_millis(12)) => if should_interrupt() { return Err(Interrupted::Cancelled); }
            }
        }
    });
    *submission = observed.get();
    if cancelled(*submission) {
        return Err(Interrupted::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(Interrupted::Timeout);
    }
    result.status = status?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projection_keeps_catalog_admission_fields_and_duplicate_semantics() {
        let digest = "a".repeat(64);
        let raw = format!(
            r#"{{"models":[{{"name":"x","name":"local","digest":"{digest}","details":{{"format":"bad","format":"gguf","quantization_level":"Q4_K_M","irrelevant":[1,2]}},"remote_host":"remote","remote_host":null,"capabilities":[0,"completion"],"unrelated":{{"nested":[true,null]}}}}],"unused":99}}"#
        );
        let full: Value = serde_json::from_str(&raw).unwrap();
        let projected = Projection::Catalog.parse(&raw).unwrap();
        let a = &full["models"][0];
        let b = &projected["models"][0];
        for field in [
            "name",
            "digest",
            "remote_host",
            "remote_model",
            "capabilities",
        ] {
            assert_eq!(a[field], b[field]);
        }
        for field in ["format", "quantization_level"] {
            assert_eq!(a["details"][field], b["details"][field]);
        }
        assert!(b["unrelated"].is_null());
        let meta = identity(&raw, "local").unwrap();
        assert_eq!(meta.digest, digest);
        assert_eq!(meta.quantization.as_deref(), Some("Q4_K_M"));
        let request =
            r#"{"model":"wrong","mo\u0064el":"local","prompt":"\u0061","options":{"n":2}}"#;
        let old: Value = serde_json::from_str(request).unwrap();
        let new = Projection::Request.parse(request).unwrap();
        assert_eq!(old["model"], new["model"]);
        assert!(new["prompt"].is_null());
    }

    #[test]
    fn projection_does_not_skip_discarded_json_validation() {
        for malformed in ["1e309", r#""\uD800""#, "[1,]", "01"] {
            for project in [Projection::Request, Projection::Catalog] {
                let raw = format!(r#"{{"model":"local","models":[],"unused":{malformed}}}"#);
                assert!(serde_json::from_str::<Value>(&raw).is_err());
                assert!(project.parse(&raw).is_err());
            }
        }
        for depth in 120..135 {
            let raw = format!(
                r#"{{"model":"local","unused":{}0{}}}"#,
                "[".repeat(depth),
                "]".repeat(depth)
            );
            assert_eq!(
                serde_json::from_str::<Value>(&raw).is_ok(),
                Projection::Request.parse(&raw).is_ok()
            );
        }
        assert!(Projection::Request
            .parse(r#"{"model":"local"} null"#)
            .is_err());
    }

    #[test]
    fn cooperating_lease_refuses_overlap_and_recovers_on_drop() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let first = lease(port).unwrap();
        assert!(lease(port).is_err());
        drop(first);
        assert!(lease(port).is_ok());
    }
}
