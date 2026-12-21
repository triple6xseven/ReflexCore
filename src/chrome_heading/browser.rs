//! One bounded browser-to-Studio exchange per native host. The extension and
//! Studio authenticate each other. This relay never receives their shared key.
use super::{read_frame, valid_code, write_frame, OpenOptions, Read, Result, Write};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA: &str = "reflexcore.browser.v1";
const PIPE_PREFIX: &str = r"\\.\pipe\ReflexCore.Chrome.Browser.";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Connect {
    schema: String,
    operation: String,
    channel: String,
    challenge: String,
    extension: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: String,
    request: String,
    proof: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    schema: String,
    operation: String,
    request: String,
    window: u32,
    tab: u32,
    total: u32,
    pinned: u32,
    audible: u32,
    discarded: u32,
    grouped: u32,
    images: u32,
    videos: u32,
    width: u32,
    height: u32,
    partial: u8,
    document: String,
    sampled: u64,
    proof: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ImageSelection {
    schema: String,
    operation: String,
    request: String,
    window: u32,
    tab: u32,
    document: String,
    width: u32,
    height: u32,
    sampled: u64,
    url: String,
    proof: String,
}

fn image_selection(bytes: &[u8], request: &str, now_ms: u64) -> Result<ImageSelection> {
    let image: ImageSelection = decode(bytes)?;
    if image.schema != SCHEMA
        || image.operation != "select_png"
        || image.request != request
        || !valid_code(&image.document)
        || !proof_shape(&image.proof)
        || image.window > i32::MAX as u32
        || image.tab > i32::MAX as u32
        || !crate::browser_media::valid_dimensions(image.width, image.height)
        || !matches!(now_ms.checked_sub(image.sampled), Some(0..=5000))
        || !crate::browser_media::valid_candidate(&image.url)
    {
        return Err("Invalid or stale image selection".into());
    }
    Ok(image)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    schema: String,
    request: String,
    accepted: bool,
    proof: String,
}

// Deserialize directly into the strict structs, never through an intermediate
// JSON map (which would silently collapse duplicate fields). Reject positional
// arrays and avoid propagating untrusted field names to stderr.
fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    if bytes.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
        return Err("Expected a browser message object".into());
    }
    serde_json::from_slice(bytes).map_err(|_| "Invalid browser message".into())
}

fn proof_shape(proof: &str) -> bool {
    proof.len() == 64
        && proof
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn connect(bytes: &[u8], extension: &str) -> Result<Connect> {
    let claim: Connect = decode(bytes)?;
    if claim.schema != SCHEMA
        || claim.operation != "connect"
        || claim.extension != extension
        || !valid_code(&claim.channel)
        || !valid_code(&claim.challenge)
    {
        return Err("Invalid browser connection".into());
    }
    Ok(claim)
}

fn request(bytes: &[u8]) -> Result<Request> {
    let reply: Request = decode(bytes)?;
    if reply.schema != SCHEMA || !valid_code(&reply.request) || !proof_shape(&reply.proof) {
        return Err("Invalid browser request".into());
    }
    Ok(reply)
}

fn observation(bytes: &[u8], request: &str, now_ms: u64) -> Result<Observation> {
    let item: Observation = decode(bytes)?;
    let tabs = [item.pinned, item.audible, item.discarded, item.grouped];
    let document_bound = if item.document == "-" {
        item.images == 0 && item.videos == 0 && item.partial == 0
    } else {
        valid_code(&item.document)
    };
    if item.schema != SCHEMA
        || item.operation != "observe"
        || item.request != request
        || !proof_shape(&item.proof)
        || !matches!(now_ms.checked_sub(item.sampled), Some(0..=5000))
        || item.window > i32::MAX as u32
        || item.tab > i32::MAX as u32
        || !(1..=10_000).contains(&item.total)
        || tabs.iter().any(|count| *count > item.total)
        || !matches!(item.images.checked_add(item.videos), Some(0..=1200))
        || item.width > 100_000
        || item.height > 100_000
        || (item.width == 0) != (item.height == 0)
        || (item.images == 0 && item.width != 0)
        || item.partial > 1
        || !document_bound
    {
        return Err("Invalid or stale browser observation".into());
    }
    Ok(item)
}

fn receipt(bytes: &[u8], request: &str) -> Result<Receipt> {
    let reply: Receipt = decode(bytes)?;
    if reply.schema != SCHEMA
        || reply.request != request
        || !reply.accepted
        || !proof_shape(&reply.proof)
    {
        return Err("Invalid browser receipt".into());
    }
    Ok(reply)
}

pub(super) fn run(
    extension: &str,
    first: &[u8],
    input: &mut impl Read,
    output: &mut impl Write,
) -> Result<()> {
    let claim = connect(first, extension)?;
    let mut pipe = OpenOptions::new()
        .read(true)
        .write(true)
        .open(format!("{PIPE_PREFIX}{}", claim.channel))?;
    write_frame(&mut pipe, &serde_json::to_vec(&claim)?)?;
    let task = request(&read_frame(&mut pipe)?)?;
    write_frame(output, &serde_json::to_vec(&task)?)?;
    let bytes = read_frame(input)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_millis()
        .try_into()?;
    let frame = match observation(&bytes, &task.request, now) {
        Ok(item) => serde_json::to_vec(&item)?,
        Err(_) => serde_json::to_vec(&image_selection(&bytes, &task.request, now)?)?,
    };
    write_frame(&mut pipe, &frame)?;
    let ack = receipt(&read_frame(&mut pipe)?, &task.request)?;
    write_frame(output, &serde_json::to_vec(&ack)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ID: &str = "abcdefghijklmnopabcdefghijklmnop";
    const NONCE: &str = "0123456789abcdef0123456789abcdef";
    const NOW: u64 = 1_798_000_000_000;

    #[test]
    fn image_review_binds_request_age_document_and_simple_path() {
        let mut item = json!({"schema":SCHEMA,"operation":"select_png","request":NONCE,
            "window":1,"tab":12,"document":NONCE,"width":1000,"height":800,
            "sampled":NOW,"url":"https://example.com/image.png","proof":"a".repeat(64)});
        let wire = serde_json::to_vec(&item).unwrap();
        assert!(image_selection(&wire, NONCE, NOW).is_ok());
        assert!(observation(&wire, NONCE, NOW).is_err());
        assert!(image_selection(&wire, NONCE, NOW + 5001).is_err());
        assert!(image_selection(&wire, &"a".repeat(32), NOW).is_err());
        for suffix in ["jpg", "JPEG", "webp"] {
            item["url"] = json!(format!("https://example.com/image.{suffix}"));
            assert!(image_selection(&serde_json::to_vec(&item).unwrap(), NONCE, NOW).is_ok());
        }
        item["height"] = json!(2160);
        for width in [3841, u32::MAX, 3840] {
            item["width"] = json!(width);
            assert_eq!(
                image_selection(&serde_json::to_vec(&item).unwrap(), NONCE, NOW).is_ok(),
                width == 3840
            );
        }
        item["url"] = json!("https://example.com/image.png?key=private");
        assert!(image_selection(&serde_json::to_vec(&item).unwrap(), NONCE, NOW).is_err());
    }

    #[test]
    fn only_a_strict_origin_bound_claim_can_select_the_browser_pipe() {
        let claim = json!({"schema":SCHEMA, "operation":"connect", "channel":NONCE,
            "challenge":"a".repeat(32), "extension":ID});
        let wire = serde_json::to_vec(&claim).unwrap();
        assert!(connect(&wire, ID).is_ok());
        assert!(connect(&wire, &"p".repeat(32)).is_err());
        assert!(serde_json::from_slice::<super::super::Request>(&wire).is_err());
        assert!(connect(
            br#"{"operation":"claim","code":"0123456789abcdef0123456789abcdef"}"#,
            ID
        )
        .is_err());
        for (field, invalid) in [
            ("channel", json!(r"..\other")),
            ("challenge", json!("A".repeat(32))),
            ("operation", json!("observe")),
            ("schema", json!(super::super::SCHEMA)),
            ("url", json!("unexpected")),
        ] {
            let mut changed = claim.clone();
            changed[field] = invalid;
            assert!(
                connect(&serde_json::to_vec(&changed).unwrap(), ID).is_err(),
                "{field}"
            );
        }
    }

    #[test]
    fn shared_framing_rejects_empty_oversized_and_truncated_messages() {
        let limit = super::super::LIMIT;
        let mut frame = Vec::new();
        assert!(write_frame(&mut frame, &[]).is_err());
        assert!(write_frame(&mut frame, &vec![0; limit + 1]).is_err());
        assert!(frame.is_empty());
        write_frame(&mut frame, &vec![1; limit]).unwrap();
        assert_eq!(read_frame(&mut frame.as_slice()).unwrap(), vec![1; limit]);
        frame.pop();
        assert!(read_frame(&mut frame.as_slice()).is_err());
        for size in [0u32, limit as u32 + 1, u32::MAX] {
            assert!(read_frame(&mut size.to_le_bytes().as_slice()).is_err());
        }
    }

    #[test]
    fn responses_reject_duplicates_unbound_receipts_and_unrecognized_fields() {
        let valid = json!({"schema":SCHEMA,"request":NONCE,"proof":"e".repeat(64)});
        let wire = valid.to_string();
        assert!(request(wire.as_bytes()).is_ok());
        let duplicate = format!(r#"{{"request":"{NONCE}",{}"#, &wire[1..]);
        assert!(request(duplicate.as_bytes()).is_err());
        let array = json!([SCHEMA, NONCE, "e".repeat(64)]);
        assert!(request(&serde_json::to_vec(&array).unwrap()).is_err());
        let mut reply = valid;
        reply["accepted"] = json!(true);
        let wire = serde_json::to_vec(&reply).unwrap();
        assert!(request(&wire).is_err());
        assert!(receipt(&wire, NONCE).is_ok());
        assert!(receipt(&wire, &"0".repeat(32)).is_err());
        reply["accepted"] = json!(false);
        assert!(receipt(&serde_json::to_vec(&reply).unwrap(), NONCE).is_err());
        reply["accepted"] = json!(true);
        reply["proof"] = json!("f".repeat(63));
        assert!(receipt(&serde_json::to_vec(&reply).unwrap(), NONCE).is_err());
    }

    #[test]
    fn only_fresh_bounded_summary_counts_are_relayed() {
        let mut item = json!({"schema":SCHEMA, "operation":"observe", "request":NONCE,
            "window":1, "tab":2, "total":5, "pinned":1, "audible":2, "discarded":1,
            "grouped":5, "images":1199, "videos":1, "width":100_000, "height":100,
            "partial":1, "document":"e".repeat(32), "sampled":NOW, "proof":"d".repeat(64)});
        let wire = serde_json::to_vec(&item).unwrap();
        assert!(observation(&wire, NONCE, NOW + 5000).is_ok());
        assert!(observation(&wire, NONCE, NOW + 5001).is_err());
        assert!(observation(&wire, NONCE, NOW - 1).is_err());
        assert!(observation(&wire, &"0".repeat(32), NOW).is_err());
        for (field, invalid) in [
            ("tab", json!(-1)),
            ("window", json!(3.5)),
            ("total", json!(0)),
            ("total", json!(10_001)),
            ("grouped", json!(6)),
            ("images", json!(u32::MAX)),
            ("videos", json!(2)),
            ("height", json!(0)),
            ("width", json!(100_001)),
            ("partial", json!(2)),
            ("document", json!("-")),
            ("proof", json!("x".repeat(64))),
        ] {
            let mut changed = item.clone();
            changed[field] = invalid;
            assert!(
                observation(&serde_json::to_vec(&changed).unwrap(), NONCE, NOW).is_err(),
                "{field}"
            );
        }
        item["document"] = json!("-");
        for key in ["images", "videos", "partial", "width", "height"] {
            item[key] = json!(0);
        }
        assert!(observation(&serde_json::to_vec(&item).unwrap(), NONCE, NOW).is_ok());
        item["title"] = json!("unexpected");
        assert!(observation(&serde_json::to_vec(&item).unwrap(), NONCE, NOW).is_err());
    }
}
