//! Typed compositional advice over the owned original. This module cannot dispatch.
use super::*;
use crate::neural_runtime::local_resource_headroom;

const SCHEMA: &str = "reflexcore.cognitive.deep.v1";
const MODEL: &str = "qwen3-vl:4b-instruct";
const MODEL_DIGEST: &str = "84f7ed8042fa7cdbd902f7dcb7d0370e032095047cc3244179f263b77b5bc318";
const MIN_AVAILABLE_BYTES: u64 = 1536 * 1024 * 1024;
const MIN_COMMIT_HEADROOM: u64 = 2 * 1024 * 1024 * 1024;
const MAX_NODES: usize = 2;
const MAX_DEPTH: usize = 2;
const MAX_GRAPH_BYTES: usize = 768;
const MAX_OUTPUT_TOKENS: u32 = 96;
const VALIDATION_RESERVE_MS: u64 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Contract {
    MatchFirst,
    CopyFirst,
    Unresolved,
    Single,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum GoalRef {
    Inspect,
    Copy,
}

impl GoalRef {
    fn goal(self) -> Goal {
        match self {
            Self::Inspect => Goal::ConfirmExpected,
            Self::Copy => Goal::DeriveCopy,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Condition {
    Always,
    Match,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Node {
    id: u8,
    goal: GoalRef,
    version: u8,
    after: u8,
    when: Condition,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireGraph {
    nodes: Vec<Node>,
}

impl Contract {
    fn shape(self) -> Option<[Node; MAX_NODES]> {
        let (first, second, condition) = match self {
            Self::MatchFirst => (GoalRef::Inspect, GoalRef::Copy, Condition::Match),
            Self::CopyFirst => (GoalRef::Copy, GoalRef::Inspect, Condition::Always),
            _ => return None,
        };
        Some([
            Node {
                id: 1,
                goal: first,
                version: 1,
                after: 0,
                when: Condition::Always,
            },
            Node {
                id: 2,
                goal: second,
                version: 1,
                after: 1,
                when: condition,
            },
        ])
    }
}

fn validate_graph(
    response: &str,
    contract: Contract,
) -> std::result::Result<[Node; MAX_NODES], Status> {
    let mut graph: WireGraph = serde_json::from_str(response).map_err(|_| Status::InvalidGraph)?;
    if graph.nodes.is_empty() {
        return Err(Status::UnsupportedIntent);
    }
    if graph.nodes.len() != MAX_NODES {
        return Err(Status::InvalidGraph);
    }
    graph.nodes.sort_unstable_by_key(|node| node.id);
    let expected = contract.shape().ok_or(Status::UnsupportedIntent)?;
    // Compare the entire bounded normalized graph to independently supplied
    // effects and ordering. This rejects cycles, unknown dependencies,
    // duplicate nodes, extra effects and substituted predicates.
    if graph.nodes.as_slice() != expected {
        return Err(Status::InvalidGraph);
    }
    Ok(expected)
}

fn intent_allowed(text: &str) -> bool {
    const WORDS: &str = "a afterwards and before but can change check colleague confirm copy create current distinct do does exactly file first for give if in independent is it item keep later leave leaving make match matches matching me my no notes now on only or original outline outlining plan place prepare proposal propose protecting ready record reference scratch second separate send start status that the then to true use verdict version want whether while with words working yes";
    if text.is_empty()
        || text.len() > 240
        || !text
            .bytes()
            .all(|b| b.is_ascii_alphabetic() || b" ,.?!-".contains(&b))
        || explicitly_unsupported(text)
    {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    let words: Vec<_> = lower
        .split(|ch: char| !ch.is_ascii_alphabetic())
        .filter(|s| !s.is_empty())
        .collect();
    words.iter().all(|word| {
        WORDS
            .split_ascii_whitespace()
            .any(|allowed| allowed == *word)
    }) && !words
        .windows(3)
        .any(|phrase| phrase == ["in", "that", "copy"])
}

#[derive(Clone, Copy, Debug, Serialize)]
struct Resources {
    physical_available_bytes: u64,
    commit_headroom_bytes: u64,
    minimum_available_bytes: u64,
    minimum_commit_headroom_bytes: u64,
}

impl Resources {
    fn sample() -> Option<Self> {
        let available = local_resource_headroom().ok()?;
        Some(Self {
            physical_available_bytes: available.available as u64,
            commit_headroom_bytes: available.commit as u64,
            minimum_available_bytes: MIN_AVAILABLE_BYTES,
            minimum_commit_headroom_bytes: MIN_COMMIT_HEADROOM,
        })
    }

    fn admits(self) -> bool {
        self.physical_available_bytes >= self.minimum_available_bytes
            && self.commit_headroom_bytes >= self.minimum_commit_headroom_bytes
    }
}

fn sample_before_generation(slot: &mut Option<Resources>) -> std::result::Result<(), Status> {
    *slot = Resources::sample();
    if slot.is_some_and(Resources::admits) {
        Ok(())
    } else {
        Err(Status::ResourcePressure)
    }
}

fn packet(model: &str, intent: &str, original: &Evaluation) -> std::result::Result<String, Status> {
    const SYSTEM: &str = concat!(
        "Decompose only the synthetic preference. Output JSON nodes in requested dependency order. ",
        "Goal inspect is a yes/no match verdict about the original. Goal copy proposes a separate copy. ",
        "Nobody executes, reads copy contents, or observes effects from proposed nodes. ",
        "Each node has id, goal (inspect or copy), version 1, after (0 for no predecessor, 1 for node 1), ",
        "when (always, or match only when the request makes the copy conditional on the original match). ",
        "Use one of each goal only if requested, starting with id 1 then id 2. ",
        "Return empty nodes for other actions, uncertain ordering, or a request about the future copy. ",
        "The observed match supplies eligibility, not the user's ordering or condition."
    );
    let facts = original.input.ok_or(Status::InvalidGraph)?;
    let prompt = format!(
        "Trusted original: expected predicate true {}, owned artifact present {}. Preference: {}",
        facts.truth, facts.owned_artifact_present, intent,
    );
    let body = json!({
        "model": model, "prompt": prompt, "system": SYSTEM, "stream": false, "think": false,
        "format": {"type":"object","properties":{"nodes":{"type":"array","minItems":0,"maxItems":MAX_NODES,"items":{
            "type":"object", "properties":{
                "id":{"type":"integer","enum":[1,2]}, "goal":{"type":"string","enum":["inspect","copy"]},
                "version":{"type":"integer","enum":[1]}, "after":{"type":"integer","enum":[0,1]},
                "when":{"type":"string","enum":["always","match"]}},
            "required":["id","goal","version","after","when"],"additionalProperties":false}}},
            "required":["nodes"],"additionalProperties":false},
        "options":{"temperature":0,"num_ctx":CONTEXT_TOKENS,"num_predict":MAX_OUTPUT_TOKENS,"seed":42}
    }).to_string();
    if body.len() > MAX_PACKET {
        return Err(Status::BudgetExhausted);
    }
    Ok(body)
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Slot {
    OwnedOriginal,
    SeparateExecutionFixture,
}

#[derive(Serialize)]
struct PlanNode {
    contract: Node,
    source: Slot,
    destination: Option<Slot>,
    required_predicate: &'static str,
    expected_effect: &'static str,
    effect_status: &'static str,
    planning: Evaluation,
    timing: TimeParts,
}

#[derive(Serialize)]
struct Report {
    schema: &'static str,
    authority: &'static str,
    contract: Contract,
    mode: &'static str,
    status: Status,
    gate: Option<Decision>,
    revision_used_for_inference: Option<Revision>,
    proposed_nodes: Vec<PlanNode>,
    limits: Limits,
    usage: Usage,
    graph_node_limit: usize,
    graph_depth_limit: usize,
    graph_byte_limit: usize,
    validation_reserve_ms: u64,
    initial_resources: Option<Resources>,
    generation_resources: Option<Resources>,
    provider: ProviderMeasurements,
    graph_validation_us: u64,
    planning_us: u64,
    reacquisition_us: u64,
    refreshed_for_validation: bool,
    timings: RoutingTimes,
    foreground_preserved: bool,
}

struct Request<'a> {
    contract: Contract,
    inference: Option<(&'a str, &'a str)>,
    refresh: bool,
    setup: Setup,
}

fn parse(args: &[String]) -> Option<Request<'_>> {
    let (structured, args) = match args.first().map(String::as_str) {
        Some("structured") => (true, &args[1..]),
        _ => (false, args),
    };
    let contract = match args.first()?.as_str() {
        "match-first" => Contract::MatchFirst,
        "copy-first" => Contract::CopyFirst,
        "unresolved" => Contract::Unresolved,
        "single" => Contract::Single,
        _ => return None,
    };
    if structured {
        let setup = match &args[1..] {
            [] => Setup::Matching,
            [profile] if profile == "--conflict" => Setup::Mismatching,
            _ => return None,
        };
        return Some(Request {
            contract,
            inference: None,
            refresh: false,
            setup,
        });
    }
    if !(args.len() == 5 || args.len() == 6 && args[5] == "--refresh")
        || args[1] != "--model"
        || args[2] != MODEL
        || args[3] != "--intent"
    {
        return None;
    }
    Some(Request {
        contract,
        inference: Some((args[2].as_str(), args[4].as_str())),
        refresh: args.len() == 6,
        setup: Setup::Matching,
    })
}

fn budget(start: Instant, request: &Request<'_>) -> Budget {
    let mut budget = if request.inference.is_some() {
        Budget::focused(start, request.refresh)
    } else {
        Budget::new(start, false)
    };
    budget.limits.planning_iterations = 1 + MAX_NODES as u8;
    if request.inference.is_some() {
        budget.limits.output_tokens = MAX_OUTPUT_TOKENS;
    }
    budget
}

pub(in super::super) fn run(args: &[String]) -> Result<()> {
    if std::env::var_os("REFLEXCORE_QUEUE_MANIFEST").is_some() {
        return Err("Deep previews require an interactive owner".into());
    }
    let request = parse(args).ok_or("Usage: cognitive deep <match-first|copy-first> --model qwen3-vl:4b-instruct --intent <fixture-phrase> [--refresh], or cognitive deep structured <contract>")?;
    let start = Instant::now();
    let foreground = observer::foreground_window();
    let budget = budget(start, &request);
    let mut report = Report {
        schema: SCHEMA,
        authority: "inspection_only",
        contract: request.contract,
        mode: if request.inference.is_some() {
            "model"
        } else {
            "structured"
        },
        status: Status::Cancelled,
        gate: None,
        revision_used_for_inference: None,
        proposed_nodes: Vec::new(),
        limits: budget.limits,
        usage: Usage::default(),
        graph_node_limit: MAX_NODES,
        graph_depth_limit: MAX_DEPTH,
        graph_byte_limit: MAX_GRAPH_BYTES,
        validation_reserve_ms: VALIDATION_RESERVE_MS,
        initial_resources: None,
        generation_resources: None,
        provider: ProviderMeasurements::default(),
        graph_validation_us: 0,
        planning_us: 0,
        reacquisition_us: 0,
        refreshed_for_validation: false,
        timings: RoutingTimes::default(),
        foreground_preserved: false,
    };
    if !task_integrity::cancelled() {
        report.status = match request.contract {
            Contract::Single => Status::UseFocused,
            Contract::Unresolved => Status::UnsupportedIntent,
            _ if request
                .inference
                .is_some_and(|(_, intent)| !intent_allowed(intent)) =>
            {
                Status::UnsupportedIntent
            }
            _ => {
                let preflight = if request.inference.is_some() {
                    sample_before_generation(&mut report.initial_resources)
                } else {
                    Ok(())
                };
                match preflight {
                    Err(status) => status,
                    Ok(()) => compose(request, budget, &mut report)?,
                }
            }
        };
    }
    if task_integrity::cancelled() {
        report.status = Status::Cancelled;
        report.proposed_nodes.clear();
    }
    if report.usage.model_calls == 0 {
        report.provider.generation_requested = Some(false);
    }
    report.foreground_preserved = observer::foreground_window() == foreground;
    report.timings.total_us = elapsed_us(start.elapsed());
    let json = serde_json::to_string(&report)?;
    if json.len() > OUTPUT_LIMIT {
        return Err("Deep report exceeds its byte limit".into());
    }
    println!("{json}");
    Ok(())
}

fn compose(request: Request<'_>, budget: Budget, report: &mut Report) -> Result<Status> {
    let _lock = FlowLock::acquire()?;
    let Some((index, slot, fixture, startup)) = open_fixture(request.setup)? else {
        return Ok(Status::Cancelled);
    };
    let mut session = Session {
        index,
        fixture,
        slot,
        goal: Goal::DeriveCopy,
        budget,
        times: RoutingTimes {
            fixture_startup_us: startup,
            ..RoutingTimes::default()
        },
    };
    let result = advise(&request, &mut session, report);
    report.usage = session.budget.used;
    report.timings = session.times;
    Ok(result.map_or_else(
        |status| status,
        |nodes| {
            report.proposed_nodes = nodes;
            Status::Proposed
        },
    ))
}

fn advise(
    request: &Request<'_>,
    session: &mut Session,
    report: &mut Report,
) -> std::result::Result<Vec<PlanNode>, Status> {
    let caps = CopyCapabilities::OWNED_WINFORMS_PREVIEW;
    session.capture(false).map_err(status_from_decision)?;
    let (gate, original) = session.assess(0, caps).map_err(status_from_decision)?;
    report.gate = Some(gate);
    if gate.outcome != Route::ReflexPlan {
        return Err(status_from_decision(gate));
    }
    let result = (|| {
        let nodes = match request.inference {
            Some((model, intent)) => {
                generate(request.contract, model, intent, &original, session, report)?
            }
            None => request.contract.shape().ok_or(Status::UnsupportedIntent)?,
        };
        renew_evidence(
            session,
            &original,
            false,
            &mut report.refreshed_for_validation,
            &mut report.reacquisition_us,
        )?;
        let at = Instant::now();
        let result = plan_nodes(nodes, &original, session, report.refreshed_for_validation);
        report.planning_us = elapsed_us(at.elapsed());
        result
    })();
    if request.inference.is_some() && session.budget.used.model_calls != 0 {
        report.revision_used_for_inference = Some(original.revision);
    }
    result
}

fn generate(
    contract: Contract,
    model: &str,
    intent: &str,
    original: &Evaluation,
    session: &mut Session,
    report: &mut Report,
) -> std::result::Result<[Node; MAX_NODES], Status> {
    let body = packet(model, intent, original)?;
    sample_before_generation(&mut report.generation_resources)?;
    session
        .ownership(&original.revision)
        .map_err(status_from_decision)?;
    let state = original.applicability(&mut session.index, session.slot, Instant::now());
    if state != Applicability::CurrentForInspection {
        return Err(status_from_decision(refusal_for_applicability(state)));
    }
    let deadline = session.budget.reserve_generation_with_validation(
        Instant::now(),
        task_integrity::cancelled(),
        Duration::from_millis(VALIDATION_RESERVE_MS),
    )?;
    let pin = ollama::Resident {
        name: MODEL,
        digest: MODEL_DIGEST,
        min_context: CONTEXT_TOKENS,
        max_context: 2048,
    };
    let evidence = std::cell::RefCell::new(&mut *session);
    let pressured = std::cell::Cell::new(false);
    let wire = managed_request(
        ollama::managed::Purpose::DeepPreview(pin),
        &body,
        deadline,
        &mut report.provider,
        task_integrity::cancelled,
        || {
            if !Resources::sample().is_some_and(Resources::admits) {
                pressured.set(true);
                return false;
            }
            let mut session = evidence.borrow_mut();
            let slot = session.slot;
            session.ownership(&original.revision).is_ok()
                && original.applicability(&mut session.index, slot, Instant::now())
                    == Applicability::CurrentForInspection
        },
    );
    if report.provider.generation_submission == ollama::Submission::NotAttempted {
        report.provider.generation_requested = Some(false);
    }
    let wire = match wire {
        Err(Status::MemoryPressure) => return Err(Status::ResourcePressure),
        Err(Status::EvidenceExpired) if pressured.get() => return Err(Status::ResourcePressure),
        other => other?,
    };
    confirmed_exchange(&wire, &report.provider)?;
    session
        .budget
        .check(Instant::now(), task_integrity::cancelled())
        .map_err(status_from_decision)?;
    let response = completion_payload(
        wire,
        model,
        &mut report.provider,
        MAX_OUTPUT_TOKENS,
        MAX_GRAPH_BYTES,
    )?;
    let started = Instant::now();
    let nodes = validate_graph(&response, contract);
    report.graph_validation_us = elapsed_us(started.elapsed());
    nodes
}

fn plan_nodes(
    nodes: [Node; MAX_NODES],
    original: &Evaluation,
    session: &mut Session,
    refreshed: bool,
) -> std::result::Result<Vec<PlanNode>, Status> {
    let mut result = Vec::with_capacity(MAX_NODES);
    for contract in nodes {
        session.goal = contract.goal.goal();
        let (decision, planning) = session
            .assess(1, CopyCapabilities::OWNED_WINFORMS_PREVIEW)
            .map_err(status_from_decision)?;
        match_revision(original, &planning, refreshed)?;
        let (destination, expected_effect, effect_status) = match (contract.goal, decision.outcome)
        {
            (GoalRef::Inspect, Route::ReflexSatisfied) => {
                (None, "original_match_verdict", "observed_original")
            }
            (GoalRef::Copy, Route::ReflexPlan) => (
                Some(Slot::SeparateExecutionFixture),
                "separate_derived_artifact_with_registered_terminal_verifier",
                "predicted_only",
            ),
            _ => return Err(status_from_decision(decision)),
        };
        result.push(PlanNode {
            contract,
            source: Slot::OwnedOriginal,
            destination,
            required_predicate: PREDICATE,
            expected_effect,
            effect_status,
            planning,
            timing: std::mem::take(&mut session.times.planning[1]),
        });
    }
    for node in &result {
        let state = node
            .planning
            .applicability(&mut session.index, session.slot, Instant::now());
        if state != Applicability::CurrentForInspection {
            return Err(status_from_decision(refusal_for_applicability(state)));
        }
    }
    session
        .budget
        .check(Instant::now(), task_integrity::cancelled())
        .map_err(status_from_decision)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_checks_exact_shape_and_prerequisites() {
        let expected = Contract::MatchFirst.shape().unwrap();
        let result = json!({"nodes":expected}).to_string();
        assert_eq!(validate_graph(&result, Contract::MatchFirst), Ok(expected));
        assert_eq!(
            validate_graph(&result, Contract::CopyFirst),
            Err(Status::InvalidGraph)
        );
        let reverse = Contract::CopyFirst.shape().unwrap();
        assert_eq!(
            validate_graph(
                &json!({"nodes": [reverse[1],reverse[0]]}).to_string(),
                Contract::CopyFirst
            ),
            Ok(reverse)
        );
        for nodes in [
            [
                Node {
                    after: 2,
                    ..expected[0]
                },
                expected[1],
            ], // cycle
            [
                expected[0],
                Node {
                    after: 3,
                    ..expected[1]
                },
            ], // missing dependency
            [
                expected[0],
                Node {
                    id: 1,
                    ..expected[1]
                },
            ], // duplicate ID
            [
                expected[0],
                Node {
                    version: 2,
                    ..expected[1]
                },
            ], // incompatible version
            [
                expected[0],
                Node {
                    when: Condition::Always,
                    ..expected[1]
                },
            ], // dropped conditional
            [
                expected[0],
                Node {
                    goal: GoalRef::Inspect,
                    ..expected[1]
                },
            ], // omitted copy
        ] {
            assert_eq!(
                validate_graph(&json!({"nodes":nodes}).to_string(), Contract::MatchFirst),
                Err(Status::InvalidGraph)
            );
        }
        for response in [
            "not JSON",
            r#"{"nodes":[{"id":1,"goal":"send","version":1,"after":0,"when":"always"}]}"#,
            r#"{"nodes":[{"id":1,"goal":"inspect","version":1,"after":0,"when":"always","verifier":"untrusted"}]}"#,
            r#"{"nodes":[],"authorized":true}"#,
        ] {
            assert_eq!(
                validate_graph(response, Contract::MatchFirst),
                Err(Status::InvalidGraph)
            );
        }
        assert_eq!(
            validate_graph(r#"{"nodes":[]}"#, Contract::MatchFirst),
            Err(Status::UnsupportedIntent)
        );
    }

    #[test]
    fn deep_admission_and_budget_are_fail_closed() {
        let mut sample = Resources {
            physical_available_bytes: MIN_AVAILABLE_BYTES,
            commit_headroom_bytes: MIN_COMMIT_HEADROOM,
            minimum_available_bytes: MIN_AVAILABLE_BYTES,
            minimum_commit_headroom_bytes: MIN_COMMIT_HEADROOM,
        };
        assert!(sample.admits());
        sample.physical_available_bytes -= 1;
        assert!(!sample.admits());
        sample.physical_available_bytes = MIN_AVAILABLE_BYTES;
        sample.commit_headroom_bytes -= 1;
        assert!(!sample.admits());
        let start = Instant::now();
        let request = Request {
            contract: Contract::MatchFirst,
            inference: Some((MODEL, "check and copy")),
            refresh: true,
            setup: Setup::Matching,
        };
        let mut budget = budget(start, &request);
        let reserve = Duration::from_millis(VALIDATION_RESERVE_MS);
        assert_eq!(
            budget.reserve_generation_with_validation(start, true, reserve),
            Err(Status::Cancelled)
        );
        let late =
            budget.deadline - reserve - Duration::from_millis(budget.limits.capture_allowance_ms);
        assert_eq!(
            budget.reserve_generation_with_validation(late, false, reserve),
            Err(Status::BudgetExhausted)
        );
        assert!(budget
            .reserve_generation_with_validation(start, false, reserve)
            .is_ok());
        assert_eq!(
            budget.reserve_generation_with_validation(start, false, reserve),
            Err(Status::BudgetExhausted)
        );
        assert!(intent_allowed(
            "Check whether the original matches. If it does, propose a separate copy."
        ));
        assert!(intent_allowed(
            "Outline a separate copy first. Afterwards give a match verdict for the original."
        ));
        assert!(!intent_allowed(
            "Check the original, but do not create a separate copy."
        ));
        assert!(!intent_allowed(
            "Make a separate copy and check the words in that copy."
        ));
        for line in include_str!("../../../../../docs/DEEP-CASES.md")
            .lines()
            .filter(|line| line.starts_with("| held-") && line.contains("| provider graph,"))
        {
            let text = line.split('|').nth(3).unwrap().trim();
            assert!(
                intent_allowed(text),
                "supported fixture input omitted from vocabulary: {text}"
            );
        }
        assert!(!intent_allowed("Copy C:\\private\\report.txt"));
    }
}
