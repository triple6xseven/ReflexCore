//! Run-local Flow inputs. Planning, dispatch and outcome attribution share the same parse.
use super::{execute_demo, execute_flow, is_assertion, parse_flow, Flow, Result};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Read;
use std::path::Path;
use std::rc::Rc;

const FILE_BYTES: usize = 2 * 1024 * 1024;
const FLOW_BYTES: usize = 8 * FILE_BYTES;
pub(super) const MAX_STEPS: usize = 32_768;

pub(crate) fn read_manifest(path: &Path) -> Result<String> {
    Ok(String::from_utf8(read_bytes(path, FILE_BYTES)?)?)
}

fn read_bytes(path: &Path, remaining: usize) -> Result<Vec<u8>> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Allow other readers. Release the handle before any UI work.
        options.share_mode(1);
    }
    let file = options.open(path)?;
    let info = file.metadata()?;
    if !info.is_file() || info.len() > FILE_BYTES as u64 {
        return Err("Expected a regular manifest file of at most 2 MiB".into());
    }
    if info.len() > remaining as u64 {
        return Err("Goal exceeds 16 MiB of distinct Flow inputs".into());
    }
    let mut bytes = Vec::with_capacity(info.len() as usize);
    file.take(FILE_BYTES.min(remaining) as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > FILE_BYTES {
        return Err("Manifest exceeds 2 MiB".into());
    }
    if bytes.len() > remaining {
        return Err("Goal exceeds 16 MiB of distinct Flow inputs".into());
    }
    Ok(bytes)
}

pub(crate) struct Prepared {
    pub(super) flow: Flow,
    demo: bool,
    digest: Option<[u8; 32]>,
}

impl Prepared {
    pub(crate) fn fingerprint(&self) -> Option<&[u8]> {
        self.digest.as_ref().map(|hash| hash.as_slice())
    }

    pub(crate) fn check_window(&self, title: &str) -> Result<()> {
        if self.demo
            || self.flow.window != title
            || self
                .flow
                .steps
                .iter()
                .any(|step| step.window.is_some() || step.path.is_some())
        {
            return Err("Guarded flows require one window and named selectors".into());
        }
        Ok(())
    }

    pub(crate) fn execute(&self) -> Result<()> {
        if self.demo {
            execute_demo(&self.flow)
        } else {
            execute_flow(&self.flow, None, None)
        }
    }
}

#[derive(Default)]
pub(crate) struct Inputs {
    loaded: HashMap<String, std::result::Result<Rc<Prepared>, String>>,
    bytes: usize,
}

impl Inputs {
    pub(crate) fn pin(&mut self, path: &str) -> Result<Rc<Prepared>> {
        // Cache rejections too. A missing input cannot change meaning mid-plan.
        if let Some(result) = self.loaded.get(path) {
            return Ok(result.clone()?);
        }
        let result = self.load(path).map(Rc::new);
        self.loaded.insert(
            path.to_owned(),
            result.as_ref().map(Rc::clone).map_err(|e| e.to_string()),
        );
        result
    }

    fn load(&mut self, path: &str) -> Result<Prepared> {
        let demo = path == "demo";
        let bytes;
        let source: &[u8] = if demo {
            include_bytes!("../../examples/smoke_flow.json")
        } else {
            bytes = read_bytes(Path::new(path), FLOW_BYTES - self.bytes)?;
            &bytes
        };
        if source.len() > FLOW_BYTES - self.bytes {
            return Err("Goal exceeds 16 MiB of distinct Flow inputs".into());
        }
        self.bytes += source.len();
        let flow = parse_flow(std::str::from_utf8(source)?)?;
        let digest = flow
            .steps
            .last()
            .filter(|s| is_assertion(&s.action))
            .map(|_| {
                let mut hash = Sha256::new();
                hash.update(b"reflexcore.flow.effect-proof.v2\0");
                hash.update(source);
                hash.finalize().into()
            });
        Ok(Prepared { flow, demo, digest })
    }

    pub(crate) fn prepare<'a>(
        &mut self,
        paths: impl Iterator<Item = &'a str>,
    ) -> Result<Vec<Rc<Prepared>>> {
        let mut steps = 0;
        paths
            .map(|path| {
                crate::task_integrity::check_cancel()?;
                let input = self.pin(path)?;
                steps += input.flow.steps.len();
                if steps > MAX_STEPS {
                    return Err("Goal exceeds 32768 planned Flow steps".into());
                }
                Ok(input)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("rc-flow-{}", crate::task_integrity::run_id()));
            fs::create_dir(&path).unwrap();
            Self(path.join("owned.json"))
        }
        fn path(&self) -> &str {
            self.0.to_str().unwrap()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
            let _ = fs::remove_dir(self.0.parent().unwrap());
        }
    }

    #[test]
    fn replacement_after_planning_cannot_change_dispatch_or_attribution() {
        let file = Scratch::new();
        let a = include_str!("../../examples/smoke_flow.json");
        let b = a.replace("ReflexCore verified 010", "Replacement");
        fs::write(file.path(), a).unwrap();
        let mut inputs = Inputs::default();
        let planned = inputs.pin(file.path()).unwrap();
        assert!(planned.check_window("ReflexCore Test Window").is_ok());
        assert!(planned.check_window("Another window").is_err());
        fs::write(file.path(), &b).unwrap();
        let selected = inputs
            .prepare([file.path(), file.path()].into_iter())
            .unwrap();
        let mut expected = Sha256::new();
        expected.update(b"reflexcore.flow.effect-proof.v2\0");
        expected.update(a.as_bytes());
        let hash = expected.finalize();
        for input in selected {
            assert!(Rc::ptr_eq(&planned, &input));
            assert_eq!(
                input.flow.steps[0].value.as_deref(),
                Some("ReflexCore verified 010")
            );
            assert_eq!(input.fingerprint(), Some(&hash[..]));
        }
        let fresh = Inputs::default().pin(file.path()).unwrap();
        assert_ne!(fresh.fingerprint(), planned.fingerprint());
        assert_eq!(fresh.flow.steps[0].value.as_deref(), Some("Replacement"));
        fs::write(file.path(), a).unwrap();
        assert_ne!(
            fresh.fingerprint(),
            inputs.pin(file.path()).unwrap().fingerprint()
        );
    }

    #[test]
    fn missing_invalid_and_unverified_inputs_cannot_receive_an_outcome() {
        let file = Scratch::new();
        let mut inputs = Inputs::default();
        assert!(inputs.pin(file.path()).is_err());
        let inspect = r#"{"schema":"reflexcore.flow.v1","name":"read","window":"test","steps":[{"action":"inspect","id":"owned"}]}"#;
        fs::write(file.path(), inspect).unwrap();
        assert!(inputs.prepare(["demo", file.path()].into_iter()).is_err());
        assert!(Inputs::default()
            .pin(file.path())
            .unwrap()
            .fingerprint()
            .is_none());
        fs::write(file.path(), [0xff]).unwrap();
        assert!(Inputs::default().pin(file.path()).is_err());
    }

    #[test]
    fn input_limits_include_repeated_steps_but_charge_shared_bytes_once() {
        let file = Scratch::new();
        let demo = include_str!("../../examples/smoke_flow.json");
        let mut padded = demo.as_bytes().to_vec();
        padded.resize(FILE_BYTES, b' ');
        fs::write(file.path(), &padded).unwrap();
        assert_eq!(read_manifest(&file.0).unwrap().len(), FILE_BYTES);
        let mut inputs = Inputs {
            bytes: FLOW_BYTES - FILE_BYTES,
            ..Inputs::default()
        };
        assert!(inputs
            .prepare([file.path(), file.path()].into_iter())
            .is_ok());
        assert_eq!(inputs.bytes, FLOW_BYTES);
        assert!(inputs.pin("demo").is_err());
        let times = MAX_STEPS / 4;
        assert!(inputs
            .prepare(std::iter::repeat(file.path()).take(times))
            .is_ok());
        assert!(inputs
            .prepare(std::iter::repeat(file.path()).take(times + 1))
            .is_err());
        padded.push(b' ');
        fs::write(file.path(), &padded).unwrap();
        assert!(read_manifest(&file.0).is_err());
        assert!(Inputs::default()
            .prepare(["demo", file.path()].into_iter())
            .is_err());
    }
}
