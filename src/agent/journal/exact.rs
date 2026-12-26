//! Names-only Windows enumeration for one run in the existing flat archive.
//! Event contents are still opened through local_files and validated by journal.
use super::{event_name, Result};
use std::{fs, io, os::windows::ffi::OsStrExt, path::Path};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, ERROR_PATH_NOT_FOUND, HANDLE},
        Storage::FileSystem::{FindClose, FindFirstFileW, FindNextFileW, WIN32_FIND_DATAW},
    },
};

struct Search(HANDLE);
impl Drop for Search {
    fn drop(&mut self) {
        unsafe {
            let _ = FindClose(self.0);
        }
    }
}

// There are at most 2049 canonical event names per run. Refuse an excessive
// set of lookalikes rather than spending unbounded time or choosing a partial result.
const LIMIT: usize = 4096;

pub(super) fn latest(directory: &Path, id: &str) -> Result<Option<String>> {
    latest_with_count(directory, id).map(|(name, _)| name)
}

fn latest_with_count(directory: &Path, id: &str) -> Result<(Option<String>, usize)> {
    debug_assert!(super::valid_run_id(id));
    // canonicalize supplies a verbatim absolute path, including for long working directories.
    let directory = match fs::canonicalize(directory) {
        Ok(directory) => directory,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((None, 0)),
        Err(e) => return Err(e.into()),
    };
    let pattern = directory.join(format!("{id}-?????.json"));
    let wide: Vec<_> = pattern.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut entry = WIN32_FIND_DATAW::default();
    let handle = match unsafe { FindFirstFileW(PCWSTR(wide.as_ptr()), &mut entry) } {
        Ok(handle) => Search(handle),
        Err(e)
            if [
                ERROR_FILE_NOT_FOUND.to_hresult(),
                ERROR_PATH_NOT_FOUND.to_hresult(),
            ]
            .contains(&e.code()) =>
        {
            return Ok((None, 0))
        }
        Err(e) => return Err(e.into()),
    };
    let mut latest: Option<String> = None;
    let mut count = 0;
    loop {
        count += 1;
        if count > LIMIT {
            return Err("Too many candidate names for one Goal run".into());
        }
        let length = entry
            .cFileName
            .iter()
            .position(|&n| n == 0)
            .unwrap_or(entry.cFileName.len());
        // DOS wildcard matching is deliberately permissive. Apply the same exact,
        // lowercase grammar as the global reader before comparing sequences.
        if let Ok(name) = String::from_utf16(&entry.cFileName[..length]) {
            if event_name(&name).is_some_and(|(found, _)| found == id)
                && latest.as_ref().is_none_or(|old| &name > old)
            {
                latest = Some(name);
            }
        }
        match unsafe { FindNextFileW(handle.0, &mut entry) } {
            Ok(()) => (),
            Err(e) if e.code() == ERROR_NO_MORE_FILES.to_hresult() => break,
            Err(e) => return Err(e.into()),
        }
    }
    Ok((latest, count))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_lookup_delivers_only_this_runs_candidates_to_the_reader() -> Result<()> {
        let path = std::env::temp_dir().join(crate::task_integrity::run_id());
        fs::create_dir(&path)?;
        let wanted = "1".repeat(56);
        let other = "2".repeat(56);
        for sequence in 0..512 {
            fs::write(path.join(format!("{other}-{sequence:05}.json")), [])?;
        }
        fs::write(path.join(format!("{wanted}-00003.json")), [])?;
        fs::write(path.join(format!("{wanted}-00000.json")), [])?;
        fs::write(path.join(format!("{wanted}-00001.pending")), [])?;
        fs::write(path.join(format!("{wanted}-zzzzz.json")), [])?;
        let (found, count) = latest_with_count(&path, &wanted)?;
        let missing = latest_with_count(&path, &"3".repeat(56))?;
        fs::remove_dir_all(path)?;
        assert_eq!(found, Some(format!("{wanted}-00003.json")));
        assert_eq!(count, 3, "unrelated archive was returned to the reader");
        assert_eq!(missing, (None, 0));
        Ok(())
    }
}
