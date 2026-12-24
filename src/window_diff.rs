//! Read-only comparison of local window inventories. A saved snapshot is data,
//! not a template for the report. Never forward arbitrary JSON from it.
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    error::Error,
    fmt,
    fs::File,
    io::{self, Read},
    num::NonZeroU32,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const BASELINE: &str = "data/windows_snapshot.json";
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const MAX_WINDOWS: usize = 4096;

#[derive(Default)]
struct MaskedTitle;
impl Serialize for MaskedTitle {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str("[private]")
    }
}

fn handle<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<String, D::Error> {
    let encoded = String::deserialize(d)?;
    let raw = encoded
        .strip_prefix("0x")
        .or_else(|| encoded.strip_prefix("0X"))
        .filter(|s| !s.is_empty() && s.len() <= 16 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|s| u64::from_str_radix(s, 16).ok())
        .filter(|n| *n != 0)
        .ok_or_else(|| de::Error::custom("invalid window handle"))?;
    Ok(format!("0x{raw:X}"))
}

#[derive(Deserialize, Serialize)]
struct Window {
    #[serde(deserialize_with = "handle")]
    hwnd: String,
    pid: NonZeroU32,
    #[serde(skip_deserializing)]
    title: MaskedTitle,
    active: bool,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

type Index = BTreeMap<String, Window>;
fn index<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Index, D::Error> {
    struct Rows;
    impl<'de> de::Visitor<'de> for Rows {
        type Value = Index;
        fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
            out.write_str("a bounded window inventory")
        }
        fn visit_seq<A: de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<Index, A::Error> {
            let mut rows = Index::new();
            while let Some(row) = seq.next_element::<Window>()? {
                if rows.len() == MAX_WINDOWS || rows.insert(row.hwnd.clone(), row).is_some() {
                    return Err(de::Error::custom("too many windows or duplicate handle"));
                }
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(Rows)
}

#[derive(Deserialize)]
struct Snapshot {
    timestamp_ms: u64,
    #[serde(deserialize_with = "index")]
    windows: Index,
}

fn compare(old: &Snapshot, new: &Snapshot) -> Value {
    // A changed owner is a removal and an addition, not a property update.
    // Even matching PID+HWND is only a comparison key, never execution authority.
    let mut added = Vec::new();
    let mut changed = Vec::new();
    for (hwnd, after) in &new.windows {
        let Some(before) = old.windows.get(hwnd).filter(|w| w.pid == after.pid) else {
            added.push(after);
            continue;
        };
        let fields: Vec<&str> = [
            ("active", before.active != after.active),
            ("x", before.x != after.x),
            ("y", before.y != after.y),
            ("width", before.width != after.width),
            ("height", before.height != after.height),
        ]
        .into_iter()
        .filter_map(|(name, changed)| changed.then_some(name))
        .collect();
        if !fields.is_empty() {
            changed.push(json!({"hwnd":hwnd,"fields":fields,"before":before,"after":after}));
        }
    }
    let removed: Vec<_> = old
        .windows
        .iter()
        .filter_map(|(hwnd, before)| {
            new.windows
                .get(hwnd)
                .is_none_or(|w| w.pid != before.pid)
                .then_some(before)
        })
        .collect();
    json!({
        "baseline_timestamp_ms":old.timestamp_ms, "current_timestamp_ms":new.timestamp_ms,
        "baseline_window_count":old.windows.len(), "current_window_count":new.windows.len(),
        "summary":{"added":added.len(),"removed":removed.len(),"changed":changed.len()},
        "added":added, "removed":removed, "changed":changed
    })
}

fn report(baseline: impl Read, capture: impl FnOnce() -> Result<Value>) -> Result<Value> {
    // Do not trust a metadata size check; the source can change while reading.
    let mut source = Vec::new();
    baseline.take(MAX_BYTES + 1).read_to_end(&mut source)?;
    if source.len() as u64 > MAX_BYTES {
        return Err("Snapshot exceeds the byte limit".into());
    }
    // serde diagnostics can contain the supplied field's literal value.
    let old: Snapshot =
        serde_json::from_slice(&source).map_err(|_| "Invalid saved window snapshot")?;
    let new: Snapshot =
        serde_json::from_value(capture()?).map_err(|_| "Invalid live window inventory")?;
    Ok(compare(&old, &new))
}

pub fn run() -> Result<()> {
    let file = match File::open(BASELINE) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err("No baseline snapshot. Run 'cargo run -- snapshot' first.".into());
        }
        Err(e) => return Err(e.into()),
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&report(file, crate::observer::capture_value)?)?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(hwnd: &str, pid: u32) -> Value {
        json!({"hwnd":hwnd,"pid":pid,"title":"Fixture memo","active":true,
            "x":0,"y":0,"width":200,"height":120})
    }
    fn snap(windows: Vec<Value>) -> Value {
        json!({"timestamp_ms":123,"windows":windows})
    }
    fn fixture(old: Value, new: Value) -> Result<Value> {
        report(serde_json::to_vec(&old)?.as_slice(), || Ok(new))
    }

    #[test]
    fn unchanged_identity_is_updated_and_reused_handle_is_replaced() {
        let old = snap(vec![row("0xA", 10), row("0x0b", 11), row("0xD", 13)]);
        let mut moved = row("0xB", 11);
        moved["active"] = json!(false);
        moved["x"] = json!(12);
        let new = snap(vec![moved, row("0xa", 22), row("0xc", 12)]);
        let out = fixture(old, new).unwrap();
        assert_eq!(out["summary"], json!({"added":2,"removed":2,"changed":1}));
        assert_eq!(out["added"][0]["pid"], 22);
        assert_eq!(out["removed"][0]["pid"], 10);
        assert_eq!(out["changed"][0]["hwnd"], "0xB");
        assert_eq!(out["changed"][0]["fields"], json!(["active", "x"]));
    }

    #[test]
    fn reports_only_inventory_fields_not_labels_or_extension_payloads() {
        let mut item = row("0xA", 10);
        item["extra"] = json!({"summary":"Fixture memo"});
        let mut changed = item.clone();
        changed["title"] = json!("Other fixture label");
        let equal = fixture(snap(vec![item.clone()]), snap(vec![changed.clone()])).unwrap();
        assert_eq!(equal["summary"], json!({"added":0,"removed":0,"changed":0}));
        changed["x"] = json!(12);
        for output in [
            fixture(snap(vec![item.clone()]), snap(vec![])).unwrap(),
            fixture(snap(vec![]), snap(vec![item.clone()])).unwrap(),
            fixture(snap(vec![item]), snap(vec![changed])).unwrap(),
        ] {
            let text = output.to_string();
            assert!(text.contains("[private]"));
            assert!(
                !text.contains("Fixture memo")
                    && !text.contains("Other fixture label")
                    && !text.contains("extra")
            );
        }
    }

    #[test]
    fn invalid_identity_or_shape_fails_before_capture_without_echoing_content() {
        let mut wrong = row("0xB", 2);
        wrong["active"] = json!("Fixture memo");
        for old in [
            snap(vec![row("0x0", 1)]),
            snap(vec![row("0xA", 0)]),
            snap(vec![row("Fixture memo", 1)]),
            snap(vec![row("0x1", 1), row("0x01", 2)]),
            json!({"windows":[],"timestamp_ms":"Fixture memo"}),
            snap(vec![wrong]),
            json!({}),
        ] {
            let text = serde_json::to_vec(&old).unwrap();
            let err = report(text.as_slice(), || {
                panic!("invalid baseline touched desktop")
            })
            .unwrap_err();
            assert_eq!(err.to_string(), "Invalid saved window snapshot");
        }
    }

    #[test]
    fn limits_are_enforced_without_sampling_live_desktop() {
        let rows: Vec<_> = (1..=MAX_WINDOWS + 1)
            .map(|id| row(&format!("0x{id:X}"), 10))
            .collect();
        assert!(fixture(snap(rows[..MAX_WINDOWS].to_vec()), snap(vec![])).is_ok());
        let text = serde_json::to_vec(&snap(rows)).unwrap();
        assert!(report(text.as_slice(), || panic!("row cap touched desktop")).is_err());
        let mut padded = br#"{"timestamp_ms":1,"windows":[]}"#.to_vec();
        padded.resize(MAX_BYTES as usize, b' ');
        assert!(report(padded.as_slice(), || Ok(snap(vec![]))).is_ok());
        padded.push(b' ');
        assert!(report(padded.as_slice(), || panic!("byte cap touched desktop")).is_err());
    }
    #[test]
    fn old_schema_reused_handle_does_not_forward_unknown_private_fields() {
        let mut baseline = row("0xA", 10);
        baseline["extra"] = json!({"secret":"synthetic-private"});
        let current = row("0xA", 20);
        let result = fixture(snap(vec![baseline]), snap(vec![current])).unwrap();
        assert_eq!(
            result["summary"],
            json!({"added":1,"removed":1,"changed":0})
        );
        assert!(!result.to_string().contains("synthetic-private"));
        assert!(!result.to_string().contains("extra"));
    }
}
