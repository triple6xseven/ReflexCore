use sha2::{Sha256, Digest};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub fn snapshot_digest(packet: &serde_json::Value) -> Result<String> {
    use serde::ser::{Serialize, SerializeMap, Serializer};
    use std::io::Write;

    struct Snapshot<'a>(&'a serde_json::Map<String, serde_json::Value>);
    impl Serialize for Snapshot<'_> {
        fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
            let mut map = serializer.serialize_map(Some(
                self.0.len() - usize::from(self.0.contains_key("native_hook_arrivals")),
            ))?;
            for (key, value) in self.0 {
                if key != "native_hook_arrivals" {
                    map.serialize_entry(key, value)?;
                }
            }
            map.end()
        }
    }

    struct DigestWriter(Sha256);
    impl Write for DigestWriter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.update(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let mut digest = DigestWriter(Sha256::new());
    serde_json::to_writer(
        &mut digest,
        &Snapshot(packet.as_object().ok_or("Invalid recovery packet")?),
    )?;
    Ok(format!("{:x}", digest.0.finalize()))
}


#[cfg(test)] use serde_json::json;
#[cfg(test)]
mod snapshot_digest_tests {
    use super::*;

    fn previous(packet: &serde_json::Value) -> String {
        let mut basis = packet.clone();
        basis.as_object_mut().unwrap().remove("native_hook_arrivals");
        format!("{:x}", Sha256::digest(basis.to_string().as_bytes()))
    }

    #[test]
    fn cursor_digest_is_byte_compatible_and_read_only() {
        for rows in [0, 1, 16, 128, 384] {
            let entries: Vec<_> = (0..rows)
                .map(|i| json!({"i": i, "path": format!("fixture/{i}/🚀"),
                    "nested": {"native_hook_arrivals": [i]}, "flags": [null, true, false],
                    "number": -1.25}))
                .collect();
            let mut packet = json!({"native_hook_arrivals":[["started",123]],
                "task":{"id":"fixture","version":1,"unresolved":entries},"effect":"unknown"});
            let copy = packet.clone();
            let digest = snapshot_digest(&packet).unwrap();
            assert_eq!(digest, previous(&packet));
            assert_eq!(packet, copy);
            packet["native_hook_arrivals"] = json!([["returned", 456]]);
            assert_eq!(snapshot_digest(&packet).unwrap(), digest);
            packet["task"]["version"] = json!(2);
            assert_ne!(snapshot_digest(&packet).unwrap(), digest);
            assert_eq!(snapshot_digest(&packet).unwrap(), previous(&packet));
        }
    }

    #[test]
    fn empty_and_missing_arrivals_match_previous() {
        for packet in [json!({}), json!({"native_hook_arrivals":[1]}),
            json!({"task": null, "effect":"unknown"})] {
            assert_eq!(snapshot_digest(&packet).unwrap(), previous(&packet));
        }
        assert!(snapshot_digest(&json!([])).is_err());
    }
}
