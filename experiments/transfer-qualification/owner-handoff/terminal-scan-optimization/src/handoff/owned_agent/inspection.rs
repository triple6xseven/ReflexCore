use super::*;
use crate::skill_registry::{folder_skill, Operation as Tool};
use std::collections::BTreeMap;

const MAX_DECISIONS: usize = 5;

struct Goal {
    required: Vec<Tool>,
    fallback: Option<Tool>,
}

fn read_only_tool(words: &str) -> Option<Tool> {
    match words {
        "empty files" | "zero-byte files" => Some(Tool::FindEmpty),
        "exact duplicates" | "identical files" | "duplicate contents" => {
            Some(Tool::FindDuplicateContent)
        }
        "largest files" | "the largest files" => Some(Tool::FindLargest),
        _ => None,
    }
}

impl Goal {
    // Match the whole supported request. A model's choice cannot grant authority
    // or stand in for portions of a goal the application does not understand.
    fn parse(brief: &str) -> AgentResult<Self> {
        let text = brief
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        let text = text.trim_end_matches(['.', '?']);
        let (primary, fallback) = match text.split_once(". if none are found, ") {
            Some((primary, clause)) => (primary, Some(clause)),
            None => (text, None),
        };
        fn request(clause: &str) -> Option<&str> {
            ["find ", "show ", "list "]
                .iter()
                .find_map(|verb| clause.strip_prefix(verb))
        }
        let refuse = || "unsupported or ambiguous folder inspection";
        let required = if primary == "which files are the largest" {
            vec![Tool::FindLargest]
        } else {
            request(primary)
                .ok_or_else(refuse)?
                .split(" and ")
                .map(|words| read_only_tool(words).ok_or_else(refuse))
                .collect::<std::result::Result<Vec<_>, _>>()?
        };
        let fallback = fallback
            .map(|clause| request(clause).and_then(read_only_tool).ok_or_else(refuse))
            .transpose()?;
        if required.len() > 3
            || required.iter().collect::<HashSet<_>>().len() != required.len()
            || fallback.is_some_and(|tool| required.len() != 1 || required.contains(&tool))
        {
            return Err(refuse().into());
        }
        Ok(Self { required, fallback })
    }

    fn objective(&self) -> String {
        let label = |tool| match tool {
            Tool::FindEmpty => "empty files",
            Tool::FindDuplicateContent => "exact duplicates",
            Tool::FindLargest => "largest files",
            _ => unreachable!("only folder operations are accepted"),
        };
        let mut objective = format!(
            "Find {}",
            self.required
                .iter()
                .copied()
                .map(label)
                .collect::<Vec<_>>()
                .join(" and ")
        );
        if let Some(tool) = self.fallback {
            objective.push_str(&format!(". If none are found, show {}", label(tool)));
        }
        objective
    }

    fn pending(&self, results: &[Finding]) -> Vec<Tool> {
        let pending: Vec<_> = self
            .required
            .iter()
            .copied()
            .filter(|tool| !results.iter().any(|result| result.tool == *tool))
            .collect();
        match (pending.is_empty(), results, self.fallback) {
            (true, [primary], Some(fallback)) if primary.groups.is_empty() => vec![fallback],
            _ => pending,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    next: String,
}

#[derive(Serialize)]
struct Finding {
    tool: Tool,
    groups: Vec<Vec<String>>,
}

fn select(
    request: &SuggestionRequest,
    goal: &Goal,
    files: &[Candidate],
    findings: &[Finding],
    pending: &[Tool],
    session: &mut LocalSession,
    deadline: Instant,
    cancelled: &impl Fn() -> bool,
) -> AgentResult<(Plan, RequestMetrics)> {
    let objective = goal.objective();
    let facts: Vec<_> = findings
        .iter()
        .map(|finding| json!({"tool":finding.tool,"verified_group_count":finding.groups.len()}))
        .collect();
    let contracts: Vec<_> = pending
        .iter()
        .copied()
        .map(|tool| json!({"tool":tool,"skill":folder_skill(tool).expect("parsed tool").id}))
        .collect();
    let prompt = format!(
        "Choose one next read-only tool from eligible_tools. All entries there are valid next \
         steps. Use the objective and verified results to choose which to run first. Return \
         its tool field in next.\nObjective: {objective}\neligible_tools: {contracts}\n\
         Regular files: {}\nVerified results: {facts}",
        files.len(),
        contracts = json!(contracts),
        facts = json!(facts)
    );
    let body = json!({
        "model":request.model, "prompt":prompt, "stream":false, "think":false, "keep_alive":"90s",
        "format":{"type":"object","additionalProperties":false,"required":["next"],
            "properties":{"next":{"type":"string","enum":pending}}},
        "options":{"temperature":0,"num_ctx":1024,"num_predict":64,"num_batch":64}
    })
    .to_string();
    model_reply(Purpose::Inspection, &body, session, deadline, cancelled)
}

fn admit(plan: Plan, pending: &[Tool]) -> AgentResult<Tool> {
    let proposal = serde_json::from_value::<Tool>(json!(plan.next)).ok();
    match proposal {
        Some(tool) if pending.contains(&tool) && folder_skill(tool).is_some() => Ok(tool),
        _ => Err("model selected an inapplicable folder skill".into()),
    }
}

// Compare equal-size nonempty files with bounded byte reads. A digest or
// filename alone cannot verify content equality.
fn duplicates(
    files: &[Candidate],
    pins: &[File],
    cancelled: &impl Fn() -> bool,
) -> AgentResult<Vec<Vec<String>>> {
    let mut sizes: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for (i, file) in files.iter().enumerate() {
        if file.bytes > 0 {
            sizes.entry(file.bytes).or_default().push(i);
        }
    }
    let mut found = Vec::new();
    for (size, indices) in sizes.into_iter().filter(|(_, group)| group.len() > 1) {
        if size > MAX_INPUT_BYTES {
            return Err("equal-size candidates exceed the one MiB comparison limit".into());
        }
        let mut contents: BTreeMap<Vec<u8>, Vec<String>> = BTreeMap::new();
        for index in indices {
            if cancelled() {
                return Err("folder inspection stopped".into());
            }
            let bytes = bounded(pins[index].try_clone()?, size)?;
            if bytes.len() as u64 != size {
                return Err("file changed before content comparison".into());
            }
            contents
                .entry(bytes)
                .or_default()
                .push(files[index].name.clone());
        }
        found.extend(contents.into_values().filter(|group| group.len() > 1));
    }
    found.sort();
    Ok(found)
}

// Read access is needed only for files participating in a byte comparison.
// Hold this complete observation for one native decision, never model waits.
fn pin_inspection(
    root: &Directory,
    boundary: &Path,
    files: &[Candidate],
    compare_contents: bool,
    cancelled: &impl Fn() -> bool,
) -> AgentResult<Vec<File>> {
    let mut pins = Vec::with_capacity(files.len());
    for candidate in files {
        if cancelled() {
            return Err("folder inspection stopped".into());
        }
        let path = root.path.join(&candidate.name);
        let pin = if compare_contents
            && candidate.bytes != 0
            && candidate.bytes <= MAX_INPUT_BYTES
            && files
                .iter()
                .any(|other| other.name != candidate.name && other.bytes == candidate.bytes)
        {
            open_owned_input(boundary, &path)?
        } else {
            pin_input(boundary, &path)?
        };
        let metadata = pin.metadata()?;
        if candidate.identity != scope::file_identity(&pin)?
            || candidate.bytes != metadata.len()
            || candidate.modified != metadata.modified()?
        {
            return Err("file changed before folder inspection".into());
        }
        pins.push(pin);
    }
    Ok(pins)
}

fn pinned_finding(
    tool: Tool,
    files: &[Candidate],
    pins: &[File],
    cancelled: &impl Fn() -> bool,
) -> AgentResult<Finding> {
    let groups = match tool {
        Tool::FindEmpty => singleton_groups(files, 0),
        Tool::FindLargest => {
            singleton_groups(files, files.iter().map(|f| f.bytes).max().unwrap_or(0))
        }
        Tool::FindDuplicateContent => duplicates(files, pins, cancelled)?,
        _ => return Err("model selected an inapplicable folder skill".into()),
    };
    Ok(Finding { tool, groups })
}

fn check_inventory(root: &Directory, boundary: &Path, files: &[Candidate]) -> AgentResult<()> {
    if draft_inventory(root, boundary)? != files {
        return Err("inventory changed during folder inspection".into());
    }
    Ok(())
}

fn inspect(
    tool: Tool,
    root: &Directory,
    boundary: &Path,
    files: &[Candidate],
    cancelled: &impl Fn() -> bool,
) -> AgentResult<Finding> {
    let pins = pin_inspection(
        root,
        boundary,
        files,
        tool == Tool::FindDuplicateContent,
        cancelled,
    )?;
    let result = pinned_finding(tool, files, &pins, cancelled)?;
    check_inventory(root, boundary, files)?;
    Ok(result)
}

enum Observation {
    Changed(Vec<Candidate>),
    Current(Option<Vec<File>>),
}

// A metadata inventory cannot establish the continued truth of a byte
// predicate: bytes can change in place without a change in length or mtime.
// When a retained duplicate finding is current, keep its read handles for
// the following native step so its proof remains valid through that step.
fn recheck_observation(
    root: &Directory,
    boundary: &Path,
    files: &[Candidate],
    findings: &[Finding],
    cancelled: &impl Fn() -> bool,
) -> AgentResult<Observation> {
    if cancelled() {
        return Err("folder inspection stopped".into());
    }
    let fresh = draft_inventory(root, boundary)?;
    if cancelled() {
        return Err("folder inspection stopped".into());
    }
    if fresh != files {
        return Ok(Observation::Changed(fresh));
    }
    let mut held = None;
    for finding in findings {
        match finding.tool {
            Tool::FindEmpty | Tool::FindLargest => {}
            Tool::FindDuplicateContent if held.is_none() => {
                let pins = pin_inspection(root, boundary, files, true, cancelled)?;
                let checked = pinned_finding(finding.tool, files, &pins, cancelled)?;
                check_inventory(root, boundary, files)?;
                if cancelled() {
                    return Err("folder inspection stopped".into());
                }
                if checked.groups != finding.groups {
                    return Ok(Observation::Changed(fresh));
                }
                held = Some(pins);
            }
            _ => return Err("unsupported retained folder finding".into()),
        }
    }
    if cancelled() {
        return Err("folder inspection stopped".into());
    }
    Ok(Observation::Current(held))
}

#[cfg(test)]
fn changed_observation(
    root: &Directory,
    boundary: &Path,
    files: &[Candidate],
    findings: &[Finding],
    cancelled: &impl Fn() -> bool,
) -> AgentResult<Option<Vec<Candidate>>> {
    Ok(
        match recheck_observation(root, boundary, files, findings, cancelled)? {
            Observation::Changed(fresh) => Some(fresh),
            Observation::Current(_) => None,
        },
    )
}

fn singleton_groups(files: &[Candidate], size: u64) -> Vec<Vec<String>> {
    files
        .iter()
        .filter(|f| f.bytes == size)
        .map(|f| vec![f.name.clone()])
        .collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preview {
    brief: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approved {
    brief: String,
    folder: PathBuf,
    skill: String,
    version: u32,
    verifier: String,
}

fn registered(brief: &str, allow_shelf: bool) -> Option<&'static crate::skill_registry::Skill> {
    let candidate = crate::skill_registry::semantic::resolve(brief)?;
    if allow_shelf && candidate.operation == Tool::PreviewShelfPng {
        return Some(candidate);
    }
    let adapter = folder_skill(candidate.operation)?;
    if !matches!(
        candidate.operation,
        Tool::FindEmpty | Tool::FindDuplicateContent | Tool::FindLargest
    ) || adapter.id != candidate.id
        || adapter.version != candidate.version
        || adapter.verifier != candidate.verifier
    {
        return None;
    }
    Some(adapter)
}

// A brief proposes a contract only. Both adapters require separate, explicit
// selections. The original inspection protocol must remain folder-only.
pub(super) fn preview(wire: &[u8], selection: bool) -> AgentResult<()> {
    let request: Preview = decode(wire)?;
    let schema = if selection {
        "reflexcore.selection.preview.v1"
    } else {
        "reflexcore.folder.preview.v1"
    };
    let mut reply = json!({"schema":schema,"status":"unsupported"});
    if let Some(skill) = registered(&request.brief, selection) {
        reply = json!({"schema":schema,"status":"selection_required",
            "skill":skill.id, "version":skill.version,"tool":skill.operation,"verifier":skill.verifier});
    }
    println!("{reply}");
    Ok(())
}

pub(super) fn check(wire: &[u8], cancelled: impl Fn() -> bool) -> AgentResult<()> {
    let clock = Instant::now();
    let request: Approved = decode(wire)?;
    let skill = registered(&request.brief, false)
        .filter(|s| {
            s.id == request.skill && s.version == request.version && s.verifier == request.verifier
        })
        .ok_or("selection no longer matches the requested inspection")?;
    if cancelled() {
        return Err("folder inspection stopped".into());
    }
    let root = Directory::owned_parent(&request.folder)?;
    let boundary = root.physical()?;
    let files = draft_inventory(&root, &boundary)?;
    let result = inspect(skill.operation, &root, &boundary, &files, &cancelled)?;
    if cancelled() {
        return Err("folder inspection stopped".into());
    }
    println!(
        "{}",
        json!({
            "schema":"reflexcore.folder.inspection.v1", "status":"completed",
            "decision_source":"registered_phrase", "decision_count":1,"model_requests":[],
            "skill":skill.id,"version":skill.version,"verifier":skill.verifier,
            "objective":skill.effect,"verification":"pinned_inventory",
            "results":[result],"files_witnessed":files.len(),
            "largest_bytes":if skill.operation == Tool::FindLargest { files.iter().map(|file| file.bytes).max() } else { None },
            "elapsed_ms":clock.elapsed().as_millis(),"peak_private_bytes":peak_private()
        })
    );
    Ok(())
}

pub(super) fn run(
    request: SuggestionRequest,
    root: &Directory,
    boundary: &Path,
    port: u16,
    deadline: Instant,
    cancelled: impl Fn() -> bool,
) -> AgentResult<()> {
    let clock = Instant::now();
    let goal = Goal::parse(&request.brief)?;
    let mut files = draft_inventory(root, boundary)?;
    let mut session = LocalSession::acquire(port)?;
    let mut requests = Vec::new();
    let mut findings = Vec::new();
    let mut trace = Vec::new();
    let mut generation = 1u32;
    let terminal_pins = loop {
        let pending = goal.pending(&findings);
        debug_assert!(!pending.is_empty());
        if cancelled() {
            return Err("folder inspection stopped".into());
        }
        if requests.len() == MAX_DECISIONS || Instant::now() >= deadline {
            return Err("incomplete folder inspection".into());
        }
        eprintln!("reflexcore-inspection-progress:planning");
        let (plan, metrics) = select(
            &request,
            &goal,
            &files,
            &findings,
            &pending,
            &mut session,
            deadline,
            &cancelled,
        )?;
        requests.push(metrics);
        if cancelled() {
            return Err("folder inspection stopped".into());
        }
        // Announce native evidence work before acquiring any leaf handles.
        // A stopped stderr consumer must not retain share-read data pins.
        eprintln!("reflexcore-inspection-progress:verifying");
        let held = match recheck_observation(root, boundary, &files, &findings, &cancelled)? {
            Observation::Changed(fresh) => {
                if generation > 1 {
                    return Err("folder changed again during replanning".into());
                }
                eprintln!("reflexcore-inspection-progress:replanning");
                trace.push(
                    json!({"generation":generation,"files":files.len(),"outcome":"superseded"}),
                );
                generation += 1;
                files = fresh;
                findings.clear();
                continue;
            }
            Observation::Current(held) => held,
        };
        let tool = admit(plan, &pending)?;
        let verified_before = findings.len();
        let pins = match held {
            Some(pins) if tool != Tool::FindDuplicateContent => pins,
            Some(_) => return Err("duplicate content finding already observed".into()),
            None => pin_inspection(
                root,
                boundary,
                &files,
                tool == Tool::FindDuplicateContent,
                &cancelled,
            )?,
        };
        let result = pinned_finding(tool, &files, &pins, &cancelled)?;
        let result_groups = result.groups.len();
        findings.push(result);
        let terminal = goal.pending(&findings).is_empty();
        // Nonterminal findings must be checked before the next model wait.
        // For the terminal finding, the independent final inventory check
        // below runs under these exact same pins: avoid scanning twice.
        if !terminal {
            check_inventory(root, boundary, &files)?;
        }
        trace.push(json!({"generation":generation,"files":files.len(),
            "observations_used":verified_before,"skill":folder_skill(tool).expect("admitted tool").id,
            "result_groups":result_groups,"outcome":"verified"}));
        if terminal {
            break pins;
        }
        // Never carry read handles through a request to the model.
    };
    if cancelled() {
        return Err("folder inspection stopped".into());
    }
    // Both retained content predicates and this last result were verified
    // under these same native handles. Recheck names and metadata before
    // sealing the response; a second byte read would observe the pinned files.
    if draft_inventory(root, boundary)? != files {
        return Err("inventory changed before returning folder inspection".into());
    }
    if cancelled() {
        return Err("folder inspection stopped".into());
    }
    let receipt = json!({"schema":"reflexcore.folder.inspection.v1","model":request.model,
            "objective":goal.objective(),"decision_source":"local_model","status":"completed",
            "verification":"pinned_inventory","model_requests":requests,"decision_count":requests.len(),
            "decision_trace":trace,"replanned":generation > 1,"changed_inventory":generation > 1,
            "results":findings,"files_witnessed":files.len(),
            "elapsed_ms":clock.elapsed().as_millis(),"peak_private_bytes":peak_private()});
    // The consumer may be slow or disconnected. Don't hold locks while
    // writing the response to its pipe.
    drop(terminal_pins);
    println!("{receipt}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_replaced_inventory_and_cancellation_before_publishing() {
        use std::fs;

        let home =
            std::env::temp_dir().join(format!("ReflexInspection-{}", task_integrity::run_id()));
        fs::create_dir(&home).unwrap();
        let first = home.join("candidate.txt");
        let kept = home.join("prior.txt");
        fs::write(&first, b"same length").unwrap();
        let root = Directory::owned_parent(&home).unwrap();
        let boundary = root.physical().unwrap();
        let observed = draft_inventory(&root, &boundary).unwrap();
        // Keep the first object alive and reuse its original name, bytes and timestamp.
        fs::rename(&first, &kept).unwrap();
        fs::write(&first, b"same length").unwrap();
        fs::File::options()
            .write(true)
            .open(&first)
            .unwrap()
            .set_modified(observed[0].modified)
            .unwrap();
        let current = draft_inventory(&root, &boundary).unwrap();
        let rejected = inspect(Tool::FindLargest, &root, &boundary, &observed, &|| false).err();
        let cancelled = inspect(Tool::FindLargest, &root, &boundary, &current, &|| true).err();
        let ties = inspect(Tool::FindLargest, &root, &boundary, &current, &|| false).unwrap();
        drop(root);
        fs::remove_file(first).unwrap();
        fs::remove_file(kept).unwrap();
        fs::remove_dir(home).unwrap();
        assert_ne!(observed[0].identity, current[0].identity);
        assert_eq!(observed[0].modified, current[0].modified);
        assert_eq!(
            rejected.unwrap().to_string(),
            "file changed before folder inspection"
        );
        assert_eq!(cancelled.unwrap().to_string(), "folder inspection stopped");
        assert_eq!(ties.groups, [["candidate.txt"], ["prior.txt"]]);
    }

    #[test]
    fn retained_duplicate_result_is_rechecked_after_same_metadata_content_change() {
        use std::fs;

        let home =
            std::env::temp_dir().join(format!("ReflexInspection-{}", task_integrity::run_id()));
        fs::create_dir(&home).unwrap();
        let a = home.join("a.txt");
        let b = home.join("b.txt");
        fs::write(&a, b"AAAA").unwrap();
        fs::write(&b, b"BBBB").unwrap();
        let root = Directory::owned_parent(&home).unwrap();
        let boundary = root.physical().unwrap();
        let files = draft_inventory(&root, &boundary).unwrap();
        let goal = Goal::parse("Find exact duplicates. If none are found, show the largest files.")
            .unwrap();
        let prior = inspect(
            Tool::FindDuplicateContent,
            &root,
            &boundary,
            &files,
            &|| false,
        )
        .unwrap();
        let findings = [prior];
        assert!(findings[0].groups.is_empty());
        assert_eq!(goal.pending(&findings), [Tool::FindLargest]);
        assert!(
            changed_observation(&root, &boundary, &files, &findings, &|| false)
                .unwrap()
                .is_none()
        );

        // The same names, identities, lengths and timestamps can describe
        // different file contents. A changed byte string with the same
        // grouping is not a changed result.
        let replace = |bytes: &[u8]| {
            fs::write(&b, bytes).unwrap();
            fs::File::options()
                .write(true)
                .open(&b)
                .unwrap()
                .set_modified(files[1].modified)
                .unwrap();
            assert_eq!(draft_inventory(&root, &boundary).unwrap(), files);
        };
        replace(b"CCCC");
        assert!(
            changed_observation(&root, &boundary, &files, &findings, &|| false)
                .unwrap()
                .is_none()
        );
        replace(b"AAAA");
        assert_eq!(fs::read(&a).unwrap(), fs::read(&b).unwrap());

        // The old 'none' must not authorize the fallback or the terminal
        // receipt. With a fresh duplicate result the goal is complete.
        let fresh = changed_observation(&root, &boundary, &files, &findings, &|| false)
            .unwrap()
            .expect("stale content finding must supersede its metadata generation");
        let current = inspect(
            Tool::FindDuplicateContent,
            &root,
            &boundary,
            &fresh,
            &|| false,
        )
        .unwrap();
        assert_eq!(current.groups, [["a.txt", "b.txt"]]);
        let current = [current];
        assert!(goal.pending(&current).is_empty());
        replace(b"BBBB");
        assert!(
            changed_observation(&root, &boundary, &files, &current, &|| false)
                .unwrap()
                .is_some()
        );
        let largest = inspect(Tool::FindLargest, &root, &boundary, &files, &|| false).unwrap();
        replace(b"CCCC");
        assert!(
            changed_observation(&root, &boundary, &files, &[largest], &|| false)
                .unwrap()
                .is_none()
        );
        assert!(changed_observation(&root, &boundary, &files, &findings, &|| true).is_err());

        drop(root);
        fs::remove_file(a).unwrap();
        fs::remove_file(b).unwrap();
        fs::remove_dir(home).unwrap();
    }

    #[test]
    fn retained_content_pins_cover_the_next_step_and_release_before_model_wait() {
        use std::fs;

        let home =
            std::env::temp_dir().join(format!("ReflexInspection-{}", task_integrity::run_id()));
        fs::create_dir(&home).unwrap();
        let a = home.join("a.txt");
        let b = home.join("b.txt");
        fs::write(&a, b"AAAA").unwrap();
        fs::write(&b, b"BBBB").unwrap();
        let root = Directory::owned_parent(&home).unwrap();
        let boundary = root.physical().unwrap();
        let files = draft_inventory(&root, &boundary).unwrap();
        let prior = inspect(
            Tool::FindDuplicateContent,
            &root,
            &boundary,
            &files,
            &|| false,
        )
        .unwrap();
        assert!(prior.groups.is_empty());

        // The first step released its handles before the model wait.
        assert!(fs::File::options().write(true).open(&b).is_ok());
        let Observation::Current(Some(pins)) =
            recheck_observation(&root, &boundary, &files, &[prior], &|| false).unwrap()
        else {
            panic!("expected checked byte observation");
        };
        // A data handle with share-read only denies a mutating open while
        // the next native decision and terminal inventory check take place.
        assert!(fs::File::options().write(true).open(&b).is_err());
        let latest = pinned_finding(Tool::FindLargest, &files, &pins, &|| false).unwrap();
        assert_eq!(latest.groups, [["a.txt"], ["b.txt"]]);
        check_inventory(&root, &boundary, &files).unwrap();
        assert!(fs::File::options().write(true).open(&a).is_err());
        drop(pins);
        assert!(fs::File::options().write(true).open(&b).is_ok());

        drop(root);
        fs::remove_file(a).unwrap();
        fs::remove_file(b).unwrap();
        fs::remove_dir(home).unwrap();
    }

    #[test]
    fn shelf_preview_cannot_bind_the_folder_adapter() {
        let brief = "Preview the selected WebP as PNG";
        assert!(registered(brief, false).is_none());
        assert_eq!(
            registered(brief, true).unwrap().operation,
            Tool::PreviewShelfPng
        );
        assert!(folder_skill(Tool::PreviewShelfPng).is_none());
    }

    #[test]
    fn whole_intent_and_omissions_are_checked() {
        for input in [
            "Delete all empty files and send the rest to my colleague.",
            "Find empty files and then delete them.",
            "Find empty files. Send me everything else.",
            "Clean up this folder.",
            "Find empty files and exact duplicates. If none are found, show largest files.",
        ] {
            assert!(Goal::parse(input).is_err(), "{input}");
        }
        let goal = Goal::parse("Find empty files and exact duplicates.").unwrap();
        let pending = goal.pending(&[]);
        assert_eq!(pending.len(), 2);
        for next in ["find_largest", "complete", "verify_saved_text"] {
            assert!(admit(Plan { next: next.into() }, &pending).is_err());
        }
    }

    #[test]
    fn conditional_fallback_uses_verified_result() {
        let goal = Goal::parse("Find exact duplicates. If none are found, show the largest files.")
            .unwrap();
        assert_eq!(goal.pending(&[]), [Tool::FindDuplicateContent]);
        let mut finding = Finding {
            tool: Tool::FindDuplicateContent,
            groups: Vec::new(),
        };
        assert_eq!(
            goal.pending(std::slice::from_ref(&finding)),
            [Tool::FindLargest]
        );
        assert!(admit(
            Plan {
                next: "complete".into()
            },
            &[Tool::FindLargest]
        )
        .is_err());
        finding.groups.push(vec!["file-a".into(), "file-b".into()]);
        let pending = goal.pending(&[finding]);
        assert!(pending.is_empty());
        assert!(admit(
            Plan {
                next: "find_largest".into()
            },
            &pending,
        )
        .is_err());
    }
}
