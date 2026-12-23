//! Closed composition contract. This module validates shapes and capabilities,
//! not operator consent, path identity, ownership, or actual effects.
use super::saved_text;
use crate::Result;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Port {
    Document,
    LiveText,
    Derived,
    Checked,
}
#[derive(Clone, Copy)]
pub(super) struct Step {
    pub(super) id: &'static str,
    pub(super) version: u8,
    pub(super) from: Option<usize>,
    pub(super) input: Option<Port>,
    pub(super) output: Port,
    permissions: u8,
}
const CREATE: u8 = 1;
const READ: u8 = 2;
const CONSUME: u8 = 4;
const DERIVE: u8 = 8;
const PUBLISH: u8 = 16;
const GRAPH: [Step; 4] = [
    Step {
        id: "editor.create_document",
        version: 1,
        from: None,
        input: None,
        output: Port::Document,
        permissions: CREATE,
    },
    Step {
        id: saved_text::ID,
        version: 1,
        from: Some(0),
        input: Some(Port::Document),
        output: Port::LiveText,
        permissions: READ,
    },
    Step {
        id: "artifact.derive_text",
        version: 1,
        from: Some(1),
        input: Some(Port::LiveText),
        output: Port::Derived,
        permissions: CONSUME | DERIVE,
    },
    Step {
        id: "artifact.verify_derived",
        version: 1,
        from: Some(2),
        input: Some(Port::Derived),
        output: Port::Checked,
        permissions: READ | PUBLISH,
    },
];
const CHAIN: [Step; 6] = [
    GRAPH[0],
    GRAPH[1],
    GRAPH[2],
    GRAPH[3],
    Step {
        from: Some(3),
        input: Some(Port::Checked),
        ..GRAPH[2]
    },
    Step {
        from: Some(4),
        ..GRAPH[3]
    },
];
fn preflight(graph: &[Step], grants: u8) -> Result<()> {
    if !(2..=8).contains(&graph.len()) || graph.last().map(|s| s.output) != Some(Port::Checked) {
        return Err("Invalid terminal port or size".into());
    }
    for (i, s) in graph.iter().enumerate() {
        let registered = GRAPH
            .iter()
            .find(|r| r.id == s.id && r.version == s.version)
            .ok_or("Unknown skill or version")?;
        let snapshot_input = registered.output == Port::Derived && s.input == Some(Port::Checked);
        if s.output != registered.output
            || (!snapshot_input && s.input != registered.input)
            || s.permissions != registered.permissions
            || grants & s.permissions != s.permissions
            || s.from != i.checked_sub(1)
            || s.input != i.checked_sub(1).map(|j| graph[j].output)
        {
            return Err("Incompatible or unauthorized skill edge".into());
        }
    }
    Ok(())
}

pub(crate) const COPY_GOAL_ID: &str = "editor.derive_copy";
const CHAIN_GOAL_ID: &str = "editor.derive_chain";
pub(crate) const COPY_START: &str = "new_owned_fixture";
pub(crate) const COPY_TARGET: &str = "checked_derived_copy";
pub(crate) const COPY_STEP_COUNT: usize = GRAPH.len();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Goal {
    Copy,
    Chain,
}

impl Goal {
    const ALL: [Self; 2] = [Self::Copy, Self::Chain];

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Copy => COPY_GOAL_ID,
            Self::Chain => CHAIN_GOAL_ID,
        }
    }

    pub(super) fn graph(self) -> &'static [Step] {
        match self {
            Self::Copy => &GRAPH,
            Self::Chain => &CHAIN,
        }
    }

    fn required(self) -> CopyCapabilities {
        CopyCapabilities(
            self.graph()
                .iter()
                .fold(0, |all, step| all | step.permissions),
        )
    }

    pub(super) fn preflight(self, grants: CopyCapabilities) -> Result<()> {
        preflight(self.graph(), grants.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Editor {
    Winforms,
    BackgroundWinforms,
    Notepad,
}

impl Editor {
    const ALL: [Self; 3] = [Self::Winforms, Self::BackgroundWinforms, Self::Notepad];

    pub(super) fn parse(text: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|editor| editor.name() == text)
            .ok_or_else(|| "Unsupported editor".into())
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Winforms => "winforms",
            Self::BackgroundWinforms => "winforms-background",
            Self::Notepad => "notepad",
        }
    }

    // Match the current queue nonce contract even for a rejected editor.
    pub(super) fn expected_attempt_len(name: &str) -> usize {
        if name == Self::Notepad.name() {
            32
        } else {
            56
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CopyCapabilities(u8);

impl CopyCapabilities {
    // Explicit, fixed grants for the v1 owned workflow. Adding a new required
    // capability to a future contract must not silently grant it to v1.
    const APPROVED_V1: Self = Self(CREATE | READ | CONSUME | DERIVE | PUBLISH);
    pub(crate) const OWNED_WINFORMS_PREVIEW: Self = Self::APPROVED_V1;
    pub(crate) const VERIFY_ONLY: Self = Self(READ);

    pub(crate) fn includes(self, required: Self) -> bool {
        self.0 & required.0 == required.0
    }

    pub(super) fn permits(self, step: &Step) -> bool {
        self.includes(Self(step.permissions))
    }

    fn parse(flags: &[String]) -> Result<Self> {
        let mut grants = 0;
        for flag in flags {
            grants |= CAPABILITIES
                .iter()
                .find(|(_, cli, _)| *cli == flag)
                .ok_or("Unknown permission")?
                .0;
        }
        Ok(Self(grants))
    }
}

const CAPABILITIES: [(u8, &str, &str); 5] = [
    (CREATE, "--create", "create"),
    (READ, "--verify", "verify"),
    (CONSUME, "--consume", "consume"),
    (DERIVE, "--derive", "derive"),
    (PUBLISH, "--publish", "publish"),
];

impl serde::Serialize for CopyCapabilities {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_seq(
            CAPABILITIES
                .into_iter()
                .filter_map(|(capability, _, label)| (self.0 & capability != 0).then_some(label)),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Target<P> {
    pub(super) path: P,
    pub(super) suffix: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Targets<P> {
    Copy(Target<P>),
    Chain(Target<P>, Target<P>),
}

impl<P> Targets<P> {
    pub(super) fn goal(&self) -> Goal {
        match self {
            Self::Copy(_) => Goal::Copy,
            Self::Chain(..) => Goal::Chain,
        }
    }

    pub(super) fn first(&self) -> &Target<P> {
        match self {
            Self::Copy(first) | Self::Chain(first, _) => first,
        }
    }

    pub(super) fn second(&self) -> Option<&Target<P>> {
        match self {
            Self::Copy(_) => None,
            Self::Chain(_, second) => Some(second),
        }
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &Target<P>> {
        std::iter::once(self.first()).chain(self.second())
    }

    fn try_map_paths<Q>(
        self,
        mut prepare: impl FnMut(&Target<P>, Option<&Target<Q>>) -> Result<Q>,
    ) -> Result<Targets<Q>> {
        let mut map = |target: Target<P>, first: Option<&Target<Q>>| -> Result<Target<Q>> {
            let path = prepare(&target, first)?;
            Ok(Target {
                path,
                suffix: target.suffix,
            })
        };
        Ok(match self {
            Self::Copy(first) => Targets::Copy(map(first, None)?),
            Self::Chain(first, second) => {
                let first = map(first, None)?;
                let second = map(second, Some(&first))?;
                Targets::Chain(first, second)
            }
        })
    }
}

// One typed execution intent enters the planner from either public CLI flags,
// a previously authenticated queue claim, or the owned focused supervisor.
// The constructor carries grants but never creates consent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Intent<P> {
    pub(super) editor: Editor,
    pub(super) targets: Targets<P>,
    pub(super) grants: CopyCapabilities,
}

impl<P> Intent<P> {
    pub(super) fn validate(self) -> Result<ValidatedIntent<P>> {
        self.targets.goal().preflight(self.grants)?;
        Ok(ValidatedIntent(self))
    }
}

// Construction proves the closed graph and its declared grants agree.
// It is not proof of permission from the operator, paths or an actual effect.
pub(super) struct ValidatedIntent<P>(Intent<P>);

impl<P> ValidatedIntent<P> {
    pub(super) fn editor(&self) -> Editor {
        self.0.editor
    }

    pub(super) fn targets(&self) -> &Targets<P> {
        &self.0.targets
    }

    pub(super) fn goal(&self) -> Goal {
        self.0.targets.goal()
    }

    pub(super) fn permits(&self, step: &Step) -> bool {
        self.0.grants.permits(step)
    }

    // Only paths may be prepared here. The exact editor, graph, suffixes,
    // target count and declared grants cannot change after validation.
    pub(super) fn try_map_paths<Q>(
        self,
        prepare: impl FnMut(&Target<P>, Option<&Target<Q>>) -> Result<Q>,
    ) -> Result<ValidatedIntent<Q>> {
        Ok(ValidatedIntent(Intent {
            editor: self.0.editor,
            targets: self.0.targets.try_map_paths(prepare)?,
            grants: self.0.grants,
        }))
    }
}

impl Intent<String> {
    pub(super) fn from_approved_parts(editor: &str, targets: Targets<String>) -> Result<Self> {
        Ok(Self {
            editor: Editor::parse(editor)?,
            targets,
            grants: CopyCapabilities::APPROVED_V1,
        })
    }

    pub(super) fn from_cli(args: &[String]) -> Result<Self> {
        let [app, output, suffix, flags @ ..] = args else {
            return Err("Expected editor, output, suffix and permissions".into());
        };
        let editor = Editor::parse(app)?;
        let first = Target {
            path: output.clone(),
            suffix: suffix.clone(),
        };
        let (targets, flags) = match flags {
            [then, path, value, rest @ ..] if then == "--then" => (
                Targets::Chain(
                    first,
                    Target {
                        path: path.clone(),
                        suffix: value.clone(),
                    },
                ),
                rest,
            ),
            _ => (Targets::Copy(first), flags),
        };
        Ok(Self {
            editor,
            targets,
            grants: CopyCapabilities::parse(flags)?,
        })
    }
}

// This is the existing private queue request wire format, not a generic
// executor. The caller must authenticate the exact bytes and consume the
// approved attempt before dispatch.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Request {
    pub(super) version: u8,
    pub(super) goal: String,
    pub(super) editor: String,
    destination: String,
    suffix: String,
    second_destination: Option<String>,
    second_suffix: Option<String>,
}

impl Request {
    pub(super) fn into_targets(self) -> Result<(String, Targets<String>)> {
        let first = Target {
            path: self.destination,
            suffix: self.suffix,
        };
        let targets = match (
            Goal::ALL.into_iter().find(|goal| goal.id() == self.goal),
            self.second_destination,
            self.second_suffix,
        ) {
            (Some(Goal::Copy), None, None) => Targets::Copy(first),
            (Some(Goal::Chain), Some(path), Some(suffix)) => {
                Targets::Chain(first, Target { path, suffix })
            }
            _ => return Err("Invalid approved graph".into()),
        };
        Ok((self.editor, targets))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct CopyEdge {
    pub id: &'static str,
    pub version: u8,
    pub from: &'static str,
    pub to: &'static str,
    pub requires: CopyCapabilities,
}

pub(super) fn copy_edges() -> [CopyEdge; COPY_STEP_COUNT] {
    let port = |state| match state {
        Port::Document => "owned_document",
        Port::LiveText => "verified_live_text",
        Port::Derived => "derived_document",
        Port::Checked => COPY_TARGET,
    };
    GRAPH.map(|step| CopyEdge {
        id: step.id,
        version: step.version,
        from: step.input.map_or(COPY_START, port),
        to: port(step.output),
        requires: CopyCapabilities(step.permissions),
    })
}

pub(crate) fn catalog() -> Vec<serde_json::Value> {
    Goal::ALL.into_iter().map(|goal| {
        let steps = goal.graph();
        serde_json::json!({"id":goal.id(),"version":1,"submission":"studio_approval",
            "adapters":Editor::ALL.map(Editor::name),
            "permissions":goal.required(),
            "outputs":steps.iter().filter(|s|s.output==Port::Checked).count(),
            "steps":steps.iter().map(|s|serde_json::json!({"skill":s.id,"version":s.version,"depends_on":s.from,
                "input":s.input.map(|p|format!("{p:?}")),"output":format!("{:?}",s.output)})).collect::<Vec<_>>()})
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn graph_rejects_missing_authority_and_invalid_edges() {
        for bit in [CREATE, READ, CONSUME, DERIVE, PUBLISH] {
            assert!(preflight(&GRAPH, 31 ^ bit).is_err())
        }
        assert!(preflight(&GRAPH, 31).is_ok());
        let mut g = GRAPH;
        g[2].from = Some(2);
        assert!(preflight(&g, 31).is_err());
        let mut g = GRAPH;
        g[3].from = Some(1);
        assert!(preflight(&g, 31).is_err());
        let mut g = GRAPH;
        g[1].version = 2;
        assert!(preflight(&g, 31).is_err());
    }

    fn args(editor: &str, chain: bool, grants: u8) -> Vec<String> {
        let mut args = vec![editor, "first.txt", "Ω"];
        if chain {
            args.extend(["--then", "second.txt", "😀"]);
        }
        for (bit, flag, _) in CAPABILITIES {
            if grants & bit != 0 {
                args.push(flag);
            }
        }
        args.into_iter().map(str::to_owned).collect()
    }

    fn request(editor: &str, chain: bool) -> serde_json::Value {
        serde_json::json!({"editor":editor,"version":1,"goal":if chain {"editor.derive_chain"} else {"editor.derive_copy"},
            "destination":"first.txt","suffix":"Ω",
            "second_destination": if chain { Some("second.txt") } else { None },
            "second_suffix": if chain {Some("😀")} else {None}})
    }

    #[test]
    fn both_entry_points_converge_without_argv_roundtrip() {
        for editor in ["winforms", "winforms-background", "notepad"] {
            for chain in [false, true] {
                let request: Request = serde_json::from_value(request(editor, chain)).unwrap();
                assert_eq!(request.version, 1);
                assert_eq!(
                    Editor::expected_attempt_len(&request.editor),
                    if editor == "notepad" { 32 } else { 56 }
                );
                let (name, targets) = request.into_targets().unwrap();
                let queued = Intent::from_approved_parts(&name, targets).unwrap();
                let cli = Intent::from_cli(&args(editor, chain, 31)).unwrap();
                assert_eq!(queued, cli);
                for grants in 0..32 {
                    let result = Intent::from_cli(&args(editor, chain, grants))
                        .unwrap()
                        .validate();
                    assert_eq!(
                        result.is_ok(),
                        grants == 31,
                        "{editor} chain={chain} grants={grants}"
                    );
                }
                let validated = cli.validate().unwrap();
                let goal = validated.goal();
                let before_count = validated.targets().iter().count();
                assert_eq!(
                    before_count,
                    goal.graph()
                        .iter()
                        .filter(|s| s.output == Port::Checked)
                        .count()
                );
                assert!(goal.graph().iter().all(|step| validated.permits(step)));
                let mut mapped = 0;
                let bound = validated
                    .try_map_paths(|target, prior: Option<&Target<String>>| {
                        mapped += 1;
                        if let Some(prior) = prior {
                            assert_eq!(prior.path, "scope/first.txt");
                        }
                        Ok(format!("scope/{}", target.path))
                    })
                    .unwrap();
                assert_eq!(mapped, before_count);
                assert_eq!(bound.goal(), goal);
                assert_eq!(bound.editor().name(), editor);
                assert_eq!(bound.targets().first().suffix, "Ω");
                assert_eq!(
                    bound.targets().second().map(|t| t.suffix.as_str()),
                    chain.then_some("😀")
                );
            }
        }
    }

    #[test]
    fn invalid_queue_shape_flags_and_mapping_fail_closed() {
        for (goal, has_path, has_suffix) in ["editor.derive_copy", "editor.derive_chain", "foreign"]
            .into_iter()
            .flat_map(|id| {
                [false, true]
                    .into_iter()
                    .flat_map(move |p| [false, true].into_iter().map(move |s| (id, p, s)))
            })
        {
            let mut raw = request("winforms", false);
            raw["goal"] = goal.into();
            raw["second_destination"] = has_path.then_some("second.txt").into();
            raw["second_suffix"] = has_suffix.then_some("😀").into();
            let input: Request = serde_json::from_value(raw).unwrap();
            assert_eq!(
                input.into_targets().is_ok(),
                (goal == "editor.derive_copy" && !has_path && !has_suffix)
                    || (goal == "editor.derive_chain" && has_path && has_suffix)
            );
        }
        let mut extra = request("notepad", false);
        extra["grant_all"] = true.into();
        assert!(serde_json::from_value::<Request>(extra).is_err());
        let mut args_with_extra = args("notepad", false, 31);
        args_with_extra.push("--unknown".into());
        assert!(Intent::from_cli(&args_with_extra).is_err());
        assert!(Intent::from_cli(&args("unregistered", false, 31)).is_err());
        assert!(Intent::from_cli(&args("winforms", true, 31)[..5]).is_err());
        let mut calls = 0;
        let result = Intent::from_cli(&args("winforms", true, 31))
            .unwrap()
            .validate()
            .unwrap()
            .try_map_paths(|_, _| {
                calls += 1;
                Result::<String>::Err("pin failed".into())
            });
        assert!(result.is_err());
        assert_eq!(calls, 1);
    }

    #[test]
    fn catalog_and_route_keep_exact_v1_wire_contract() {
        use serde_json::json;
        let copy = json!({
            "id":"editor.derive_copy","version":1,"submission":"studio_approval",
            "adapters":["winforms","winforms-background","notepad"],
            "permissions":["create","verify","consume","derive","publish"],"outputs":1,
            "steps":[
                {"skill":"editor.create_document","version":1,"depends_on":null,"input":null,"output":"Document"},
                {"skill":"artifact.verify_saved_text","version":1,"depends_on":0,"input":"Document","output":"LiveText"},
                {"skill":"artifact.derive_text","version":1,"depends_on":1,"input":"LiveText","output":"Derived"},
                {"skill":"artifact.verify_derived","version":1,"depends_on":2,"input":"Derived","output":"Checked"}
            ]
        });
        let mut chain = copy.clone();
        chain["id"] = "editor.derive_chain".into();
        chain["outputs"] = 2.into();
        chain["steps"].as_array_mut().unwrap().extend([
            json!({"skill":"artifact.derive_text","version":1,"depends_on":3,"input":"Checked","output":"Derived"}),
            json!({"skill":"artifact.verify_derived","version":1,"depends_on":4,"input":"Derived","output":"Checked"})
        ]);
        assert_eq!(catalog(), vec![copy, chain]);
        assert_eq!(
            serde_json::to_value(copy_edges()).unwrap(),
            json!([
                {"id":"editor.create_document","version":1,"from":"new_owned_fixture","to":"owned_document","requires":["create"]},
                {"id":"artifact.verify_saved_text","version":1,"from":"owned_document","to":"verified_live_text","requires":["verify"]},
                {"id":"artifact.derive_text","version":1,"from":"verified_live_text","to":"derived_document","requires":["consume","derive"]},
                {"id":"artifact.verify_derived","version":1,"from":"derived_document","to":"checked_derived_copy","requires":["verify","publish"]}
            ])
        );
        assert!(Goal::Copy.preflight(CopyCapabilities::VERIFY_ONLY).is_err());
        assert!(Goal::Copy
            .preflight(CopyCapabilities::OWNED_WINFORMS_PREVIEW)
            .is_ok());
    }
}
