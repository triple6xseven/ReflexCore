//! A terminated Windows process can leave its stage behind; PIDs are reusable.
//! The caller supplies an atomic create-new opener, never an exists/open pair.
use std::io;

pub(crate) const STAGE_SUFFIX: &str = ".fidx-partial";
const SLOTS: usize = 8;

pub(crate) fn claim<T>(
    pid: u32,
    mut create_new: impl FnMut(&str) -> io::Result<T>,
) -> io::Result<(T, String)> {
    for slot in 0..SLOTS {
        let name = if slot == 0 {
            format!(".reflex-fidx-{pid}{STAGE_SUFFIX}")
        } else {
            format!(".reflex-fidx-{pid}-{slot}{STAGE_SUFFIX}")
        };
        match create_new(&name) {
            Ok(object) => return Ok((object, name)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "No free FIDX staging slot",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write as _};
    #[test]
    fn two_incarnations_can_publish_without_adopting_each_others_stage() -> io::Result<()> {
        let dir =
            std::env::temp_dir().join(format!("reflex-stage-slot-test-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let open = |name: &str| {
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dir.join(name))
        };
        let (mut original, old_name) = claim(99, open)?;
        original.write_all(b"old interrupted stage")?;
        drop(original);
        let (mut next, new_name) = claim(99, open)?;
        assert_ne!(old_name, new_name);
        next.write_all(b"new snapshot")?;
        drop(next);
        assert_eq!(fs::read(dir.join(&old_name))?, b"old interrupted stage");
        assert_eq!(fs::read(dir.join(&new_name))?, b"new snapshot");
        // Remove only the two objects created in this exclusive test folder.
        fs::remove_file(dir.join(old_name))?;
        fs::remove_file(dir.join(new_name))?;
        fs::remove_dir(dir)
    }
    #[test]
    fn bounded_collisions_do_not_hide_permission_or_io_errors() {
        let mut calls = Vec::new();
        let err = claim::<()>(42, |name| {
            calls.push(name.to_owned());
            Err(io::ErrorKind::AlreadyExists.into())
        })
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(calls.len(), SLOTS);
        calls.sort();
        calls.dedup();
        assert_eq!(calls.len(), SLOTS);
        let mut denied = 0;
        assert_eq!(
            claim::<()>(42, |_| {
                denied += 1;
                Err(io::ErrorKind::PermissionDenied.into())
            })
            .unwrap_err()
            .kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(denied, 1);
    }
}
