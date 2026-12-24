//! Strictly diagnostic projection of reported events from an opt-in private
//! Studio episode. This is intentionally NOT an EpisodeV1 reader, a verified
//! transition source, a game action interface, or a source of training labels.
mod causal;

use super::contract::TransferResult;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::io::Read;

const SCHEMA: &str = "reflexcore.transfer.gamex-observation.v1";
const REPORT_SCHEMA: &str = "reflexcore.transfer.gamex-inspection.v1";
const MAX_BYTES: usize = 64 * 1024;
const MAX_EVENTS: usize = 320;
const MAX_RECEIVE_MS: u64 = 600_000;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ReceiveTimeBasis {
    StudioMonotonicReceiveMs,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Attribution {
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum EventKind {
    PhaseReported,
    ContextReported,
    DispatchReported,
    ChangeReported,
    CounterObserved,
    ObservationGap,
    ObservationReconfirmed,
    IntermediateObserved,
    MonitoringStarted,
    FinalReportReceived,
}

impl EventKind {
    const ALL: [Self; 10] = [
        Self::PhaseReported,
        Self::ContextReported,
        Self::DispatchReported,
        Self::ChangeReported,
        Self::CounterObserved,
        Self::ObservationGap,
        Self::ObservationReconfirmed,
        Self::IntermediateObserved,
        Self::MonitoringStarted,
        Self::FinalReportReceived,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::PhaseReported => "phase_reported",
            Self::ContextReported => "context_reported",
            Self::DispatchReported => "dispatch_reported",
            Self::ChangeReported => "change_reported",
            Self::CounterObserved => "counter_observed",
            Self::ObservationGap => "observation_gap",
            Self::ObservationReconfirmed => "observation_reconfirmed",
            Self::IntermediateObserved => "intermediate_observed",
            Self::MonitoringStarted => "monitoring_started",
            Self::FinalReportReceived => "final_report_received",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalKind {
    ReportedFinal,
    Cancelled,
    Blocked,
    Unknown,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    seq: usize,
    received_ms: u64,
    kind: EventKind,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Terminal {
    kind: TerminalKind,
    received_ms: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ObservationReport {
    schema: String,
    episode_id: String,
    receive_time_basis: ReceiveTimeBasis,
    attribution: Attribution,
    #[serde(deserialize_with = "bounded_events")]
    events: Vec<Event>,
    terminal: Terminal,
}

fn bounded_events<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<Event>, D::Error> {
    super::wire::bounded_seq(input, MAX_EVENTS, "Game X observation event count outside bounds")
}

#[derive(Debug, Serialize)]
pub struct GameXInspection {
    pub schema: &'static str,
    pub events: usize,
    /// Number of *reported events* of each class, not actions, transitions,
    /// effect counts, or success/failure labels.
    pub coverage: BTreeMap<&'static str, usize>,
    pub terminal: TerminalKind,
    pub attribution: &'static str,
    pub trust: &'static str,
    pub trainable_decisions: usize,
}

fn opaque_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        && id.bytes().any(|b| b != b'0')
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Inspection {
    Legacy(GameXInspection),
    Causal(causal::Inspection),
}

#[derive(Deserialize)]
struct SchemaProbe {
    schema: String,
}

/// Compatibility entry point: legacy Game X reports retain their exact
/// shape; generic causal v2 uses a distinct schema and report. Neither
/// admits training data or authorizes an effect.
pub fn inspect(input: impl Read) -> TransferResult<Inspection> {
    let mut bytes = Vec::new();
    input
        .take((causal::MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "transfer observation read failed".to_owned())?;
    if bytes.len() > causal::MAX_BYTES {
        return Err("transfer observation exceeds byte limit".into());
    }
    let schema: SchemaProbe = serde_json::from_slice(&bytes)
        .map_err(|_| "invalid transfer observation format".to_owned())?;
    match schema.schema.as_str() {
        SCHEMA => inspect_legacy(&bytes).map(Inspection::Legacy),
        causal::SCHEMA => causal::inspect(&bytes).map(Inspection::Causal),
        _ => Err("unknown transfer observation schema".into()),
    }
}

fn inspect_legacy(bytes: &[u8]) -> TransferResult<GameXInspection> {
    if bytes.len() > MAX_BYTES {
        return Err("Game X observation exceeds byte limit".into());
    }
    // Never echo unexpected keys or values from a private file.
    let report: ObservationReport = serde_json::from_slice(bytes)
        .map_err(|_| "Invalid Game X observation format".to_owned())?;
    let ReceiveTimeBasis::StudioMonotonicReceiveMs = report.receive_time_basis;
    let Attribution::Unknown = report.attribution;
    if report.schema != SCHEMA || !opaque_id(&report.episode_id) {
        return Err("Unknown Game X observation schema or episode identity".into());
    }
    if !(4..=MAX_EVENTS).contains(&report.events.len()) {
        return Err("Game X observation event count outside bounds".into());
    }
    let mut coverage: BTreeMap<_, usize> = EventKind::ALL
        .into_iter()
        .map(|kind| (kind.name(), 0))
        .collect();
    let mut previous_ms = 0;
    for (index, event) in report.events.iter().enumerate() {
        // The exporter emits the four initial, accepted phases and refuses
        // reports ending before the private observation phase. These markers
        // still aren't authorization: this inspector accepts no authority.
        if event.seq != index + 1
            || event.received_ms < previous_ms
            || event.received_ms > MAX_RECEIVE_MS
            || (event.kind == EventKind::PhaseReported) != (index < 4)
        {
            return Err("Game X observation events are malformed or out of order".into());
        }
        *coverage
            .get_mut(event.kind.name())
            .expect("closed event kind") += 1;
        previous_ms = event.received_ms;
    }
    if report.terminal.received_ms < previous_ms || report.terminal.received_ms > MAX_RECEIVE_MS {
        return Err("Game X observation terminal time outside bounds".into());
    }
    if report.terminal.kind == TerminalKind::ReportedFinal && coverage["final_report_received"] == 0
    {
        return Err("Reported final without any final report event".into());
    }
    Ok(GameXInspection {
        schema: REPORT_SCHEMA,
        events: report.events.len(),
        coverage,
        terminal: report.terminal.kind,
        attribution: "unknown",
        trust: "reported_observations_only",
        trainable_decisions: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn event(seq: usize, received_ms: u64, kind: &str) -> Value {
        json!({"seq": seq, "received_ms": received_ms, "kind":kind})
    }

    fn unknown() -> Value {
        json!({
            "schema": SCHEMA, "episode_id": "0123456789abcdef0123456789abcdef",
            "receive_time_basis": "studio_monotonic_receive_ms", "attribution":"unknown",
            "events": [
                event(1,0,"phase_reported"),event(2,1,"phase_reported"),
                event(3,2,"phase_reported"),event(4,3,"phase_reported"),
                event(5,5,"dispatch_reported"),event(6,5,"change_reported"),
                event(7,6,"observation_gap"),event(8,7,"intermediate_observed")
            ],
            "terminal":{"kind":"unknown","received_ms":8}
        })
    }

    fn read(value: Value) -> TransferResult<GameXInspection> {
        match inspect(serde_json::to_vec(&value).unwrap().as_slice())? {
            Inspection::Legacy(r) => Ok(r),
            _ => Err("expected legacy report".into()),
        }
    }

    #[test]
    fn coverage_does_not_invent_transitions_or_reward() {
        let report = read(unknown()).unwrap();
        assert_eq!(report.events, 8);
        assert_eq!(report.coverage["dispatch_reported"], 1);
        assert_eq!(report.coverage["counter_observed"], 0);
        assert_eq!(report.coverage["observation_gap"], 1);
        assert_eq!(report.terminal, TerminalKind::Unknown);
        assert_eq!(report.trainable_decisions, 0);
    }

    #[test]
    fn provisional_final_is_not_terminal_and_terminal_is_not_training() {
        let mut report = unknown();
        report["events"]
            .as_array_mut()
            .unwrap()
            .push(event(9, 8, "final_report_received"));
        report["terminal"]["kind"] = json!("cancelled");
        let canceled = read(report.clone()).unwrap();
        assert_eq!(canceled.terminal, TerminalKind::Cancelled);
        assert_eq!(canceled.coverage["final_report_received"], 1);
        report["terminal"]["kind"] = json!("reported_final");
        let final_report = read(report).unwrap();
        assert_eq!(final_report.terminal, TerminalKind::ReportedFinal);
        assert_eq!(final_report.trainable_decisions, 0);
        let mut no_final = unknown();
        no_final["terminal"]["kind"] = json!("reported_final");
        assert!(read(no_final).is_err());
    }

    #[test]
    fn rejects_unknown_data_and_noncanonical_values() {
        for (field, value) in [
            ("schema", json!("other")),
            ("episode_id", json!("00000000000000000000000000000000")),
            ("episode_id", json!("A123456789abcdef0123456789abcdef")),
            ("receive_time_basis", json!("capture_timestamp")),
            ("attribution", json!("known")),
            ("profile", json!("secret")),
        ] {
            let mut item = unknown();
            item[field] = value;
            assert!(read(item).is_err());
        }
        for (field, value) in [
            ("seq", json!(5)),
            ("received_ms", json!(4)),
            ("received_ms", json!(600001)),
            ("kind", json!("damage")),
            ("kind", json!("phase_reported")),
            ("coordinates", json!([10, 42])),
        ] {
            let mut item = unknown();
            item["events"][5][field] = value;
            assert!(read(item).is_err());
        }
        let mut item = unknown();
        item["terminal"]["received_ms"] = json!(1);
        assert!(read(item).is_err());
        let mut item = unknown();
        item["terminal"]["score"] = json!(100);
        assert!(read(item).is_err());
        assert!(inspect("{}".as_bytes()).is_err());
        let duplicate = serde_json::to_string(&unknown()).unwrap().replace(
            "\"attribution\":\"unknown\"",
            "\"attribution\":\"unknown\",\"attribution\":\"unknown\"",
        );
        assert!(inspect(duplicate.as_bytes()).is_err());
    }

    #[test]
    fn enforces_bounds_without_truncating() {
        let mut item = unknown();
        let events = item["events"].as_array_mut().unwrap();
        for index in 9..=MAX_EVENTS {
            events.push(event(index, 8, "context_reported"));
        }
        assert_eq!(read(item.clone()).unwrap().events, MAX_EVENTS);
        item["events"]
            .as_array_mut()
            .unwrap()
            .push(event(MAX_EVENTS + 1, 8, "context_reported"));
        assert!(read(item).is_err());
        assert!(inspect(vec![b' '; MAX_BYTES + 1].as_slice()).is_err());
        let mut item = unknown();
        item["events"].as_array_mut().unwrap().truncate(3);
        assert!(read(item).is_err());
    }
}
