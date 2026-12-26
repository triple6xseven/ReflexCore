//! Shared selected-file observation contract for installed SQLite and the
//! independent FIDX content experiment. Selection and parent pins are supplied
//! by each backend; data is reopened from the inspected object, never its path.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Metadata {
    pub(super) size: Option<i64>,
    pub(super) created: Option<i64>,
    pub(super) modified: Option<i64>,
    pub(super) attributes: u32,
}

impl Metadata {
    fn matches(self, observed: Self) -> bool {
        // Equal unknown timestamps cannot establish the required witness.
        self.size.is_some_and(|size| size >= 0)
            && self.created.is_some()
            && self.modified.is_some()
            && self == observed
    }
}

#[cfg(windows)]
pub(super) use windows_io::Witness;

#[cfg(windows)]
mod windows_io {
    use super::super::{
        keywords::{refusal, MAX_FILE_BYTES},
        windows,
    };
    use super::Metadata;
    use crate::local_files;
    use ::windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            ReOpenFile, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_SHARE_READ,
        },
    };
    use std::os::windows::{
        fs::MetadataExt,
        io::{AsRawHandle, FromRawHandle},
    };
    use std::{
        fs::File,
        io::{self, Read},
    };

    pub(crate) struct Witness<'a> {
        pub(crate) volume: &'a str,
        pub(crate) file_id: &'a str,
        pub(crate) metadata: Metadata,
    }

    impl Witness<'_> {
        fn check(&self, file: &File) -> io::Result<u64> {
            let metadata = file.metadata()?;
            if !metadata.is_file()
                || metadata.file_attributes() & local_files::UNSAFE_ATTRIBUTES != 0
                || !self.metadata.matches(Metadata {
                    size: i64::try_from(metadata.file_size()).ok(),
                    created: windows::milliseconds(metadata.creation_time() as i64),
                    modified: windows::milliseconds(metadata.last_write_time() as i64),
                    attributes: metadata.file_attributes(),
                })
            {
                return Err(refusal("Indexed file metadata changed or is unavailable"));
            }
            let (volume, identity) = windows::physical_file_id(local_files::object_identity(file)?);
            let info = local_files::standard_info(file)?;
            if self.file_id == "00000000000000000000000000000000"
                || self.file_id != identity
                || self.volume != volume
                || info.NumberOfLinks != 1
                || info.DeletePending
                || info.Directory
            {
                return Err(refusal("Indexed file identity or link witness changed"));
            }
            let size = metadata.file_size();
            if size > MAX_FILE_BYTES {
                return Err(refusal("Selected file exceeds the 64 KiB content limit"));
            }
            Ok(size)
        }

        pub(crate) fn read(
            &self,
            attributes: &File,
            modified_since: Option<i64>,
        ) -> io::Result<Option<Vec<u8>>> {
            let size = self.check(attributes)?;
            // A date skip is still backed by live metadata, without opening bytes.
            if modified_since.is_some_and(|cutoff| {
                self.metadata
                    .modified
                    .is_some_and(|modified| modified < cutoff)
            }) {
                return Ok(None);
            }
            let handle = unsafe {
                ReOpenFile(
                    HANDLE(attributes.as_raw_handle()),
                    FILE_GENERIC_READ.0,
                    FILE_SHARE_READ,
                    FILE_FLAG_OPEN_REPARSE_POINT,
                )
            }
            .map_err(io::Error::from)?;
            let file = unsafe { File::from_raw_handle(handle.0) };
            self.check(&file)?;
            let mut bytes = Vec::with_capacity(size as usize);
            (&file).take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 != size {
                return Err(refusal("Selected file size changed during content reading"));
            }
            self.check(&file)?;
            Ok(Some(bytes))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_metadata_required_and_each_field_is_independent() {
        let baseline = Metadata {
            size: Some(0),
            created: Some(-20),
            modified: Some(0),
            attributes: 32,
        };
        assert!(baseline.matches(baseline));
        for changed in [
            Metadata {
                size: Some(1),
                ..baseline
            },
            Metadata {
                created: Some(-21),
                ..baseline
            },
            Metadata {
                modified: Some(1),
                ..baseline
            },
            Metadata {
                attributes: 33,
                ..baseline
            },
        ] {
            assert!(!baseline.matches(changed));
            assert!(!changed.matches(baseline));
        }
        for unknown in [
            Metadata {
                size: None,
                ..baseline
            },
            Metadata {
                size: Some(-1),
                ..baseline
            },
            Metadata {
                created: None,
                ..baseline
            },
            Metadata {
                modified: None,
                ..baseline
            },
        ] {
            assert!(!unknown.matches(unknown));
            assert!(!unknown.matches(baseline));
        }
    }
}
