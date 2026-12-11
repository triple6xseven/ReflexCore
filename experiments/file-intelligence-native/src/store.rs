use crate::{mapping::ReadView, source};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufWriter, Read, Seek, SeekFrom, Write};
use std::os::windows::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows_sys::Win32::{
    Foundation::GENERIC_READ,
    Storage::FileSystem::{
        FileDispositionInfo, SetFileInformationByHandle, DELETE, FILE_ATTRIBUTE_OFFLINE,
        FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_READ,
    },
};

const LEGACY_MAGIC: &[u8; 8] = b"RCFIDX02";
const ROOTED_MAGIC: &[u8; 8] = b"RCFIDX03";
const OBSERVED_MAGIC: &[u8; 8] = b"RCFIDX04";
const MANAGED_MAGIC: &[u8; 8] = b"RCFIDX05";
const LINK_WITNESS_MAGIC: &[u8; 8] = b"RCFIDX06";
const LEGACY_HEADER_SIZE: usize = 80;
const ROOTED_HEADER_SIZE: usize = 100;
const OBSERVED_HEADER_SIZE: usize = 108;
const MANAGED_HEADER_SIZE: usize = 124;
const OBSERVED_UTC_OFFSET: usize = 68;
const MANAGED_TOKEN_OFFSET: usize = OBSERVED_UTC_OFFSET + 8;
const CHECKSUM_SIZE: usize = 32;
const DIRECTORY_SIZE: usize = 8;
const ROW_SIZE: usize = 52;
const KEY_END_SIZE: usize = 4;
const FILE_LIMIT: usize = 512 * 1024 * 1024;
const ROW_LIMIT: usize = 5_000_000;
const DIRECTORY_LIMIT: usize = 100_000;
const ROW_INPUT_LIMIT: usize = 256 * 1024;
const HEADER_INPUT_LIMIT: usize = 16 * 1024 * 1024;
const IMPORT_BUFFER: usize = 256 * 1024;
const ABSENT: u32 = u32::MAX;
// Arena offsets are below the 512 MiB file limit, leaving this bit free.
const SINGLE_LINK: u32 = 1 << 31;
const PARENT_MASK: u32 = (1 << 28) - 1;
const IS_DIRECTORY: u32 = 1 << 28;
const HAS_SIZE: u32 = 1 << 29;
const HAS_CREATED: u32 = 1 << 30;
const HAS_MODIFIED: u32 = 1 << 31;

#[derive(Deserialize)]
pub(crate) struct InputHeader {
    pub(crate) scope: i64,
    pub(crate) generation: i64,
    pub(crate) root: String,
    pub(crate) volume: Option<String>,
    pub(crate) root_binding: Option<InputRootBinding>,
    pub(crate) observed_utc_ms: Option<i64>,
    // A JSON Lines importer cannot confer managed scope ownership.
    #[serde(skip)]
    pub(crate) managed_token: Option<[u8; 16]>,
    #[serde(skip)]
    pub(crate) link_witnesses: bool,
    pub(crate) directories: Vec<InputDirectory>,
    pub(crate) rows: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct InputRootBinding {
    pub(crate) file_id: String,
    pub(crate) coverage: Coverage,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub(crate) enum Coverage {
    Complete = 1,
    Partial = 2,
}

impl Coverage {
    fn decode(value: u32) -> io::Result<Self> {
        match value {
            1 => Ok(Self::Complete),
            2 => Ok(Self::Partial),
            _ => Err(invalid("Invalid snapshot source coverage")),
        }
    }
}

#[derive(Clone, Copy)]
struct RootBinding {
    file_id: [u8; 16],
    coverage: Coverage,
}

fn lower_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn volume_serial(volume: Option<&str>) -> io::Result<u64> {
    volume
        .filter(|value| lower_hex(value, 16))
        .and_then(|value| u64::from_str_radix(value, 16).ok())
        .ok_or_else(|| invalid("Bound source requires a Windows volume serial"))
}

pub(crate) fn parse_file_id(value: &str) -> io::Result<[u8; 16]> {
    if !lower_hex(value, 32) {
        return Err(invalid("Invalid snapshot source file ID"));
    }
    let mut file_id = [0; 16];
    for (byte, offset) in file_id.iter_mut().zip((0..32).step_by(2)) {
        *byte = u8::from_str_radix(&value[offset..offset + 2], 16)
            .map_err(|_| invalid("Invalid snapshot source file ID"))?;
    }
    Ok(file_id)
}

impl RootBinding {
    fn from_input(binding: &InputRootBinding) -> io::Result<Self> {
        Ok(Self {
            file_id: parse_file_id(&binding.file_id)?,
            coverage: binding.coverage,
        })
    }
}

#[derive(Deserialize)]
pub(crate) struct InputDirectory {
    pub(crate) relative: String,
    pub(crate) key: String,
}

#[derive(Deserialize)]
pub(crate) struct InputRow(
    pub(crate) i64,
    pub(crate) u32,
    pub(crate) String,
    pub(crate) String,
    pub(crate) String,
    pub(crate) bool,
    pub(crate) Option<i64>,
    pub(crate) Option<i64>,
    pub(crate) Option<i64>,
    pub(crate) u32,
    pub(crate) Option<String>,
    #[serde(skip)] pub(crate) bool,
);

pub(crate) struct MetadataRow<'a> {
    bytes: &'a [u8],
    arena: &'a [u8],
}

impl<'a> MetadataRow<'a> {
    pub(crate) fn id(&self) -> i64 {
        i64_at(self.bytes, 0)
    }

    fn flags(&self) -> u32 {
        u32_at(self.bytes, 44)
    }

    pub(crate) fn parent(&self) -> u32 {
        self.flags() & PARENT_MASK
    }

    pub(crate) fn is_directory(&self) -> bool {
        self.flags() & IS_DIRECTORY != 0
    }

    pub(crate) fn extension(&self) -> &'a str {
        text_at(self.arena, u32_at(self.bytes, 36)).expect("validated extension")
    }

    fn number(&self, flag: u32, offset: usize) -> Option<i64> {
        (self.flags() & flag != 0).then(|| i64_at(self.bytes, offset))
    }

    pub(crate) fn size(&self) -> Option<i64> {
        self.number(HAS_SIZE, 8)
    }

    pub(crate) fn created(&self) -> Option<i64> {
        self.number(HAS_CREATED, 16)
    }

    pub(crate) fn modified(&self) -> Option<i64> {
        self.number(HAS_MODIFIED, 24)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Row<'a> {
    pub(crate) id: i64,
    pub(crate) parent: u32,
    pub(crate) name: &'a str,
    pub(crate) extension: &'a str,
    pub(crate) is_directory: bool,
    pub(crate) size: Option<i64>,
    pub(crate) created: Option<i64>,
    pub(crate) modified: Option<i64>,
    pub(crate) attributes: u32,
    pub(crate) file_id: Option<&'a str>,
    pub(crate) single_link: bool,
}

pub(crate) struct Snapshot {
    view: ReadView,
    scope: i64,
    generation: i64,
    root: u32,
    volume: u32,
    header_size: usize,
    root_binding: Option<RootBinding>,
    observed_utc_ms: Option<i64>,
    managed_token: Option<[u8; 16]>,
    link_witnesses: bool,
    rows: usize,
    directories: usize,
    key_ends_start: usize,
    row_start: usize,
    arena_start: usize,
    keys_start: usize,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn u32_at(part: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(part[offset..offset + 4].try_into().unwrap())
}

fn i64_at(part: &[u8], offset: usize) -> i64 {
    i64::from_le_bytes(part[offset..offset + 8].try_into().unwrap())
}

fn bounds(
    header_size: usize,
    rows: usize,
    directories: usize,
) -> io::Result<(usize, usize, usize)> {
    if rows > ROW_LIMIT || directories > DIRECTORY_LIMIT || (rows > 0 && directories == 0) {
        return Err(invalid("Snapshot record count is outside its bounds"));
    }
    let key_ends_start = header_size + directories * DIRECTORY_SIZE;
    let row_start = key_ends_start + rows * KEY_END_SIZE;
    Ok((key_ends_start, row_start, row_start + rows * ROW_SIZE))
}

fn text_at(arena: &[u8], offset: u32) -> io::Result<&str> {
    let start = offset as usize;
    let length = arena
        .get(start..start + 4)
        .ok_or_else(|| invalid("String offset is outside the snapshot"))?;
    let size = u32_at(length, 0) as usize;
    let end = (start + 4)
        .checked_add(size)
        .ok_or_else(|| invalid("Snapshot string length overflow"))?;
    let bytes = arena
        .get(start + 4..end)
        .ok_or_else(|| invalid("String length is outside the snapshot"))?;
    std::str::from_utf8(bytes).map_err(|_| invalid("Snapshot string is not UTF-8"))
}

impl Snapshot {
    pub(crate) fn open(path: &Path, remap: bool) -> io::Result<Self> {
        Self::read(Self::open_file(path, GENERIC_READ)?, remap)
    }

    pub(crate) fn retire(
        path: &Path,
        verify: impl FnOnce(&Self) -> io::Result<()>,
    ) -> io::Result<()> {
        let file = Self::open_file(path, GENERIC_READ | DELETE)?;
        let snapshot = Self::read(file.try_clone()?, false)?;
        verify(&snapshot)?;
        // Release our own mapped view while retaining the same open object.
        // Windows denied write and delete sharing throughout verification.
        drop(snapshot);
        let removal = FILE_DISPOSITION_INFO { DeleteFile: true };
        let result = unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfo,
                std::ptr::from_ref(&removal).cast(),
                std::mem::size_of_val(&removal) as u32,
            )
        };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn open_file(path: &Path, access: u32) -> io::Result<File> {
        if crate::publication::is_stage(path) {
            return Err(invalid("Staged snapshots cannot be opened"));
        }
        OpenOptions::new()
            .access_mode(access)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
    }

    fn read(file: File, remap: bool) -> io::Result<Self> {
        let metadata = file.metadata()?;
        if !metadata.is_file()
            || metadata.file_attributes()
                & (FILE_ATTRIBUTE_REPARSE_POINT
                    | FILE_ATTRIBUTE_OFFLINE
                    | FILE_ATTRIBUTE_RECALL_ON_OPEN
                    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
                != 0
            || !(LEGACY_HEADER_SIZE as u64..=FILE_LIMIT as u64).contains(&metadata.len())
        {
            return Err(invalid("Expected an ordinary bounded snapshot file"));
        }
        let view = ReadView::new(file, metadata.len() as usize)?;
        let bytes = view.bytes();
        let header_size = match &bytes[..8] {
            legacy if legacy == LEGACY_MAGIC => LEGACY_HEADER_SIZE,
            rooted if rooted == ROOTED_MAGIC && bytes.len() >= ROOTED_HEADER_SIZE => {
                ROOTED_HEADER_SIZE
            }
            observed if observed == OBSERVED_MAGIC && bytes.len() >= OBSERVED_HEADER_SIZE => {
                OBSERVED_HEADER_SIZE
            }
            managed
                if (managed == MANAGED_MAGIC || managed == LINK_WITNESS_MAGIC)
                    && bytes.len() >= MANAGED_HEADER_SIZE =>
            {
                MANAGED_HEADER_SIZE
            }
            _ => return Err(invalid("Invalid or unsupported snapshot format")),
        };
        let header_fields = header_size - CHECKSUM_SIZE;
        let scope = i64_at(bytes, 8);
        let generation = i64_at(bytes, 16);
        let rows = u32_at(bytes, 24) as usize;
        let directories = u32_at(bytes, 28) as usize;
        let (key_ends_start, row_start, arena_start) = bounds(header_size, rows, directories)?;
        let keys_start = arena_start
            .checked_add(u32_at(bytes, 32) as usize)
            .ok_or_else(|| invalid("Snapshot arena exceeds its bounds"))?;
        if scope <= 0
            || generation <= 0
            || keys_start.checked_add(u32_at(bytes, 44) as usize) != Some(bytes.len())
        {
            return Err(invalid("Snapshot header does not match the stored data"));
        }
        let root = u32_at(bytes, 36);
        let volume = u32_at(bytes, 40);
        let mut digest = Sha256::new();
        digest.update(&bytes[..header_fields]);
        digest.update(&bytes[header_size..]);
        if digest.finalize()[..] != bytes[header_fields..header_size] {
            return Err(invalid("Snapshot checksum does not match"));
        }
        let root_binding = if header_size >= ROOTED_HEADER_SIZE {
            Some(RootBinding {
                file_id: bytes[48..64].try_into().unwrap(),
                coverage: Coverage::decode(u32_at(bytes, 64))?,
            })
        } else {
            None
        };
        let observed_utc_ms = if header_size >= OBSERVED_HEADER_SIZE {
            let observed = i64_at(bytes, OBSERVED_UTC_OFFSET);
            if observed <= 0 {
                return Err(invalid("Invalid snapshot observation time"));
            }
            Some(observed)
        } else {
            None
        };
        let managed_token = if header_size == MANAGED_HEADER_SIZE {
            let token = bytes[MANAGED_TOKEN_OFFSET..MANAGED_TOKEN_OFFSET + 16]
                .try_into()
                .unwrap();
            if token == [0; 16] {
                return Err(invalid("Invalid managed snapshot token"));
            }
            Some(token)
        } else {
            None
        };
        let link_witnesses = &bytes[..8] == LINK_WITNESS_MAGIC;
        let mut snapshot = Self {
            view,
            scope,
            generation,
            root,
            volume,
            header_size,
            root_binding,
            observed_utc_ms,
            managed_token,
            link_witnesses,
            rows,
            directories,
            key_ends_start,
            row_start,
            arena_start,
            keys_start,
        };
        snapshot.validate()?;
        if remap {
            snapshot.view.remap()?;
        }
        Ok(snapshot)
    }

    fn validate(&self) -> io::Result<()> {
        let bytes = self.view.bytes();
        let arena = &bytes[self.arena_start..self.keys_start];
        let keys = &bytes[self.keys_start..];
        let root = text_at(arena, self.root)?;
        if root.is_empty() {
            return Err(invalid("Snapshot root is empty"));
        }
        let volume = (self.volume != ABSENT)
            .then(|| text_at(arena, self.volume))
            .transpose()?;
        if let Some(binding) = self.root_binding {
            source::validate_path(Path::new(root))?;
            volume_serial(volume)?;
            if binding.file_id == [0; 16] {
                return Err(invalid("Invalid snapshot source file ID"));
            }
        }
        for directory in bytes[self.header_size..self.key_ends_start].chunks_exact(DIRECTORY_SIZE) {
            text_at(arena, u32_at(directory, 0))?;
            text_at(arena, u32_at(directory, 4))?;
        }
        let mut previous = None;
        let mut start = 0;
        for index in 0..self.rows {
            let part = self.row_bytes(index);
            let id = i64_at(part, 0);
            let end = self.key_end(index);
            let key = keys
                .get(start..end)
                .and_then(|value| std::str::from_utf8(value).ok())
                .ok_or_else(|| invalid("Invalid folded key bounds or UTF-8"))?;
            start = end;
            if id <= 0
                || (u32_at(part, 44) & PARENT_MASK) as usize >= self.directories
                || previous.is_some_and(|prior| prior >= (key, id))
            {
                return Err(invalid("Snapshot rows are invalid or out of order"));
            }
            let name = u32_at(part, 32);
            if name != ABSENT {
                text_at(arena, name)?;
            }
            text_at(arena, u32_at(part, 36))?;
            let file_id = u32_at(part, 40);
            if file_id != ABSENT {
                let single = file_id & SINGLE_LINK != 0;
                let identity = text_at(arena, file_id & !SINGLE_LINK)?;
                if single
                    && (!self.link_witnesses
                        || u32_at(part, 44) & IS_DIRECTORY != 0
                        || parse_file_id(identity)? == [0; 16])
                {
                    return Err(invalid("Invalid snapshot single-link witness"));
                }
            }
            previous = Some((key, id));
        }
        if start != keys.len() {
            return Err(invalid("Folded key arena contains unreferenced bytes"));
        }
        Ok(())
    }

    fn text(&self, offset: u32) -> &str {
        // The mapping is immutable and validate checked all referenced strings.
        text_at(
            &self.view.bytes()[self.arena_start..self.keys_start],
            offset,
        )
        .expect("validated snapshot string")
    }

    fn row_bytes(&self, index: usize) -> &[u8] {
        assert!(index < self.rows);
        let start = self.row_start + index * ROW_SIZE;
        &self.view.bytes()[start..start + ROW_SIZE]
    }

    pub(crate) fn scope(&self) -> i64 {
        self.scope
    }

    pub(crate) fn generation(&self) -> i64 {
        self.generation
    }

    pub(crate) fn root(&self) -> &str {
        self.text(self.root)
    }

    pub(crate) fn volume(&self) -> Option<&str> {
        (self.volume != ABSENT).then(|| self.text(self.volume))
    }

    pub(crate) fn observed_utc_ms(&self) -> Option<i64> {
        self.observed_utc_ms
    }

    pub(crate) fn managed_token(&self) -> Option<[u8; 16]> {
        self.managed_token
    }

    pub(crate) fn root_file_id(&self) -> Option<[u8; 16]> {
        self.root_binding.map(|binding| binding.file_id)
    }

    pub(crate) fn complete_coverage(&self) -> Option<bool> {
        self.root_binding
            .map(|binding| binding.coverage == Coverage::Complete)
    }

    pub(crate) fn pin_content_root(&self) -> io::Result<(u64, Vec<File>)> {
        let binding = self
            .root_binding
            .ok_or_else(|| invalid("Content requires a bound FIDX v3 source"))?;
        let root = Path::new(self.root());
        source::content_root(root)?;
        let volume = volume_serial(self.volume())?;
        Ok((volume, source::pin(root, volume, binding.file_id)?))
    }

    pub(crate) fn len(&self) -> usize {
        self.rows
    }

    pub(crate) fn directory_count(&self) -> usize {
        self.directories
    }

    fn key_end(&self, index: usize) -> usize {
        u32_at(
            self.view.bytes(),
            self.key_ends_start + index * KEY_END_SIZE,
        ) as usize
    }

    pub(crate) fn key(&self, index: usize) -> &str {
        assert!(index < self.rows);
        let start = if index == 0 {
            0
        } else {
            self.key_end(index - 1)
        };
        let end = self.key_end(index);
        std::str::from_utf8(&self.view.bytes()[self.keys_start + start..self.keys_start + end])
            .expect("validated folded key")
    }

    pub(crate) fn metadata(&self, index: usize) -> MetadataRow<'_> {
        MetadataRow {
            bytes: self.row_bytes(index),
            arena: &self.view.bytes()[self.arena_start..self.keys_start],
        }
    }

    pub(crate) fn row(&self, index: usize) -> Row<'_> {
        let metadata = self.metadata(index);
        let file_id = u32_at(metadata.bytes, 40);
        let name = u32_at(metadata.bytes, 32);
        Row {
            id: metadata.id(),
            parent: metadata.parent(),
            name: if name == ABSENT {
                self.key(index)
            } else {
                self.text(name)
            },
            extension: metadata.extension(),
            is_directory: metadata.is_directory(),
            size: metadata.size(),
            created: metadata.created(),
            modified: metadata.modified(),
            attributes: u32_at(metadata.bytes, 48),
            file_id: (file_id != ABSENT).then(|| self.text(file_id & !SINGLE_LINK)),
            single_link: file_id != ABSENT && file_id & SINGLE_LINK != 0,
        }
    }

    fn directory_bytes(&self, index: u32) -> &[u8] {
        assert!((index as usize) < self.directories);
        let start = self.header_size + index as usize * DIRECTORY_SIZE;
        &self.view.bytes()[start..start + DIRECTORY_SIZE]
    }

    pub(crate) fn directory_relative(&self, index: u32) -> &str {
        self.text(u32_at(self.directory_bytes(index), 0))
    }

    pub(crate) fn directory_key(&self, index: u32) -> &str {
        self.text(u32_at(self.directory_bytes(index), 4))
    }
}

struct Arena<W> {
    writer: W,
    len: usize,
    limit: usize,
}

impl<W: Write> Arena<W> {
    fn put(&mut self, text: &str) -> io::Result<u32> {
        let start = self.len;
        let len = 4 + text.len();
        if len > self.limit - self.len {
            return Err(io::Error::new(
                io::ErrorKind::StorageFull,
                "Snapshot byte limit reached",
            ));
        }
        self.writer.write_all(&(text.len() as u32).to_le_bytes())?;
        self.writer.write_all(text.as_bytes())?;
        self.len += len;
        Ok(start as u32)
    }

    fn optional(&mut self, text: Option<&str>) -> io::Result<u32> {
        text.map_or(Ok(ABSENT), |value| self.put(value))
    }

    fn finish(mut self) -> io::Result<usize> {
        self.writer.flush()?;
        Ok(self.len)
    }
}

struct SectionWriter<'a> {
    file: &'a File,
    offset: u64,
}

impl<'a> SectionWriter<'a> {
    fn buffered(file: &'a File, offset: usize) -> BufWriter<Self> {
        BufWriter::with_capacity(
            IMPORT_BUFFER,
            Self {
                file,
                offset: offset as u64,
            },
        )
    }
}

impl Write for SectionWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // Windows updates the handle's shared position. Each section issues
        // every underlying write at its own logical offset.
        let written = self.file.seek_write(bytes, self.offset)?;
        self.offset += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Default)]
struct PackedKeys {
    chunks: Vec<Vec<u8>>,
    len: usize,
}

impl PackedKeys {
    fn push(&mut self, mut bytes: &[u8]) {
        self.len += bytes.len();
        while !bytes.is_empty() {
            if self
                .chunks
                .last()
                .is_none_or(|chunk| chunk.len() == IMPORT_BUFFER)
            {
                self.chunks.push(Vec::with_capacity(IMPORT_BUFFER));
            }
            let chunk = self.chunks.last_mut().expect("allocated a key chunk");
            let count = bytes.len().min(IMPORT_BUFFER - chunk.len());
            chunk.extend_from_slice(&bytes[..count]);
            bytes = &bytes[count..];
        }
    }

    fn write_to(self, mut output: impl Write) -> io::Result<()> {
        for chunk in self.chunks {
            output.write_all(&chunk)?;
        }
        Ok(())
    }
}
fn bounded_line(input: &mut impl BufRead, bytes: &mut Vec<u8>, limit: usize) -> io::Result<usize> {
    bytes.clear();
    let size = (&mut *input)
        .take(limit as u64 + 1)
        .read_until(b'\n', bytes)?;
    if size > limit {
        return Err(invalid("Snapshot import line exceeds its limit"));
    }
    Ok(size)
}

fn line<T: DeserializeOwned>(
    input: &mut impl BufRead,
    bytes: &mut Vec<u8>,
    limit: usize,
) -> io::Result<T> {
    if bounded_line(input, bytes, limit)? == 0 {
        return Err(invalid("Snapshot import ended early"));
    }
    serde_json::from_slice(bytes).map_err(io::Error::other)
}

fn write_row(
    arena: &mut Arena<impl Write>,
    record: InputRow,
    extensions: &mut BTreeMap<String, u32>,
    link_witnesses: bool,
    mut bytes: impl Write,
) -> io::Result<()> {
    let InputRow(
        id,
        parent,
        name,
        key,
        extension,
        is_directory,
        size,
        created,
        modified,
        attrs,
        file_id,
        single_link,
    ) = record;
    let name_offset = if key == name {
        ABSENT
    } else {
        arena.put(&name)?
    };
    // Normal file extensions repeat often. Keep this table small even for
    // fixtures constructed with a different extension on every row.
    let extension_offset = if let Some(&offset) = extensions.get(&extension) {
        offset
    } else {
        let offset = arena.put(&extension)?;
        if extensions.len() < 4096 {
            extensions.insert(extension, offset);
        }
        offset
    };
    if single_link
        && (!link_witnesses
            || is_directory
            || parse_file_id(file_id.as_deref().unwrap_or_default())? == [0; 16])
    {
        return Err(invalid("Invalid input single-link witness"));
    }
    let file_id = arena.optional(file_id.as_deref())? | u32::from(single_link) * SINGLE_LINK;
    let flags = parent
        | (u32::from(is_directory) * IS_DIRECTORY)
        | (u32::from(size.is_some()) * HAS_SIZE)
        | (u32::from(created.is_some()) * HAS_CREATED)
        | (u32::from(modified.is_some()) * HAS_MODIFIED);
    for value in [
        id,
        size.unwrap_or_default(),
        created.unwrap_or_default(),
        modified.unwrap_or_default(),
    ] {
        bytes.write_all(&value.to_le_bytes())?;
    }
    for value in [name_offset, extension_offset, file_id, flags, attrs] {
        bytes.write_all(&value.to_le_bytes())?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuildPhase {
    BodyFlush,
    Sync,
    Publish,
}

pub(crate) fn build(path: &Path, input: impl BufRead, max_bytes: Option<u64>) -> io::Result<()> {
    build_with(path, input, max_bytes, None, |_| Ok(()))
}

pub(crate) fn refresh(
    previous: &Path,
    path: &Path,
    input: impl BufRead,
    max_bytes: Option<u64>,
) -> io::Result<()> {
    let previous = Snapshot::open(previous, false)?;
    build_with(path, input, max_bytes, Some(&previous), |_| Ok(()))
}

fn build_with(
    path: &Path,
    mut input: impl BufRead,
    max_bytes: Option<u64>,
    previous: Option<&Snapshot>,
    mut checkpoint: impl FnMut(BuildPhase) -> io::Result<()>,
) -> io::Result<()> {
    let mut buffer = Vec::new();
    let manifest: InputHeader = line(&mut input, &mut buffer, HEADER_INPUT_LIMIT)?;
    let mut remaining = manifest.rows;
    let rows = std::iter::from_fn(move || {
        if remaining > 0 {
            remaining -= 1;
            return Some(line(&mut input, &mut buffer, ROW_INPUT_LIMIT));
        }
        match bounded_line(&mut input, &mut buffer, ROW_INPUT_LIMIT) {
            Ok(0) => None,
            Ok(_) => Some(Err(invalid("Snapshot import has extra rows"))),
            Err(error) => Some(Err(error)),
        }
    });
    write_snapshot(
        path,
        manifest,
        rows,
        max_bytes,
        previous,
        |phase| match phase {
            BuildPhase::Publish => Ok(()),
            phase => checkpoint(phase),
        },
    )
}

pub(crate) fn write_snapshot(
    path: &Path,
    manifest: InputHeader,
    mut rows: impl Iterator<Item = io::Result<InputRow>>,
    max_bytes: Option<u64>,
    previous: Option<&Snapshot>,
    mut checkpoint: impl FnMut(BuildPhase) -> io::Result<()>,
) -> io::Result<()> {
    if manifest.scope <= 0 || manifest.generation <= 0 || manifest.root.is_empty() {
        return Err(invalid("Snapshot import header has an invalid identity"));
    }
    let root_binding = manifest
        .root_binding
        .as_ref()
        .map(RootBinding::from_input)
        .transpose()?;
    if let Some(observed) = manifest.observed_utc_ms {
        if observed <= 0 {
            return Err(invalid("Invalid snapshot observation time"));
        }
        if root_binding.is_none() {
            return Err(invalid(
                "Snapshot observation time requires a source binding",
            ));
        }
    }
    if let Some(token) = manifest.managed_token {
        if token == [0; 16] || manifest.observed_utc_ms.is_none() {
            return Err(invalid(
                "Managed snapshot requires a nonzero token and an observation time",
            ));
        }
    }
    if let Some(prior) = previous {
        let expected = prior
            .root_binding
            .ok_or_else(|| invalid("Previous snapshot has no source binding"))?;
        let provided = root_binding.ok_or_else(|| invalid("Refresh requires a source binding"))?;
        if prior.scope() != manifest.scope
            || prior.generation().checked_add(1) != Some(manifest.generation)
            || prior.root() != manifest.root
            || prior.volume() != manifest.volume.as_deref()
            || expected.file_id != provided.file_id
            || prior.managed_token() != manifest.managed_token
        {
            return Err(invalid(
                "Refresh does not match the previous scope, root or next generation",
            ));
        }
    }
    let (magic, header_size) = if manifest.link_witnesses {
        if manifest.managed_token.is_none() {
            return Err(invalid("Link witnesses require a managed snapshot"));
        }
        (LINK_WITNESS_MAGIC, MANAGED_HEADER_SIZE)
    } else if manifest.managed_token.is_some() {
        (MANAGED_MAGIC, MANAGED_HEADER_SIZE)
    } else if manifest.observed_utc_ms.is_some() {
        (OBSERVED_MAGIC, OBSERVED_HEADER_SIZE)
    } else if root_binding.is_some() {
        (ROOTED_MAGIC, ROOTED_HEADER_SIZE)
    } else {
        (LEGACY_MAGIC, LEGACY_HEADER_SIZE)
    };
    let (key_ends_start, row_start, arena_start) =
        bounds(header_size, manifest.rows, manifest.directories.len())?;
    let source_path = Path::new(&manifest.root);
    let source_identity = root_binding
        .map(|binding| {
            if binding.file_id == [0; 16] {
                return Err(invalid("Invalid snapshot source file ID"));
            }
            source::validate_path(source_path)?;
            Ok((volume_serial(manifest.volume.as_deref())?, binding.file_id))
        })
        .transpose()?;
    let _source_pins = source_identity
        .map(|(volume, file_id)| source::pin(source_path, volume, file_id))
        .transpose()?;
    let destination = crate::publication::Destination::open(path)?;
    let available = destination.available()?;
    let limit = available
        .min(max_bytes.unwrap_or(u64::MAX))
        .min(FILE_LIMIT as u64) as usize;
    let minimum = arena_start
        + 4
        + manifest.root.len()
        + manifest.volume.as_ref().map_or(0, |text| 4 + text.len())
        + manifest
            .directories
            .iter()
            .map(|directory| 8 + directory.relative.len() + directory.key.len())
            .sum::<usize>();
    if minimum > limit {
        return Err(io::Error::new(io::ErrorKind::StorageFull, format!(
            "Snapshot needs at least {minimum} bytes, above the {limit}-byte limit ({available} bytes available)"
        )));
    }
    let stage = destination.stage()?;
    let mut output = &stage.file;
    // The header, with its magic and digest, is deliberately written last.
    let mut directories = SectionWriter::buffered(&output, header_size);
    let mut key_ends = SectionWriter::buffered(&output, key_ends_start);
    let mut cold_rows = SectionWriter::buffered(&output, row_start);
    // The packed lane follows the variable-size arena. Its final offset is
    // unknown until import ends, so retain its bytes without geometric growth.
    let mut keys = PackedKeys::default();
    let mut arena = Arena {
        writer: SectionWriter::buffered(&output, arena_start),
        len: 0,
        limit: limit - arena_start,
    };
    let root = arena.put(&manifest.root)?;
    let volume = arena.optional(manifest.volume.as_deref())?;
    for directory in &manifest.directories {
        directories.write_all(&arena.put(&directory.relative)?.to_le_bytes())?;
        directories.write_all(&arena.put(&directory.key)?.to_le_bytes())?;
    }
    let mut previous: Option<(String, i64)> = None;
    let mut extensions = BTreeMap::new();
    for _ in 0..manifest.rows {
        let record = rows
            .next()
            .transpose()?
            .ok_or_else(|| invalid("Snapshot import ended early"))?;
        if record.0 <= 0
            || record.1 as usize >= manifest.directories.len()
            || previous
                .as_ref()
                .is_some_and(|(key, id)| (key.as_str(), *id) >= (&record.3, record.0))
        {
            return Err(invalid(
                "Snapshot import has an invalid or out-of-order row",
            ));
        }
        // End offsets are indexed by the same ordinal as the cold row.
        let next_key_end = keys.len + record.3.len();
        arena.limit = (limit - arena_start)
            .checked_sub(next_key_end)
            .filter(|&limit| limit >= arena.len)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::StorageFull, "Snapshot byte limit reached")
            })?;
        keys.push(record.3.as_bytes());
        key_ends.write_all(&(next_key_end as u32).to_le_bytes())?;
        previous = Some((record.3.clone(), record.0));
        write_row(
            &mut arena,
            record,
            &mut extensions,
            manifest.link_witnesses,
            &mut cold_rows,
        )?;
    }
    if rows.next().transpose()?.is_some() {
        return Err(invalid("Snapshot import has extra rows"));
    }
    checkpoint(BuildPhase::BodyFlush)?;
    let arena_len = arena.finish()?;
    for mut section in [directories, key_ends, cold_rows] {
        section.flush()?;
    }
    let header_fields = header_size - CHECKSUM_SIZE;
    let mut header = Vec::with_capacity(header_fields);
    header.extend_from_slice(magic);
    header.extend_from_slice(&manifest.scope.to_le_bytes());
    header.extend_from_slice(&manifest.generation.to_le_bytes());
    for value in [
        manifest.rows as u32,
        manifest.directories.len() as u32,
        arena_len as u32,
        root,
        volume,
        keys.len as u32,
    ] {
        header.extend_from_slice(&value.to_le_bytes());
    }
    if let Some(binding) = root_binding {
        header.extend_from_slice(&binding.file_id);
        header.extend_from_slice(&(binding.coverage as u32).to_le_bytes());
    }
    if let Some(observed) = manifest.observed_utc_ms {
        header.extend_from_slice(&observed.to_le_bytes());
    }
    if let Some(token) = manifest.managed_token {
        header.extend_from_slice(&token);
    }
    debug_assert_eq!(header.len(), header_fields);
    let mut digest = Sha256::new();
    digest.update(&header);
    let keys_start = arena_start + arena_len;
    let payload_len = (keys_start + keys.len - header_size) as u64;
    output.seek(SeekFrom::Start(keys_start as u64))?;
    keys.write_to(&mut output)?;
    output.seek(SeekFrom::Start(header_size as u64))?;
    if io::copy(&mut output, &mut digest)? != payload_len {
        return Err(invalid("Snapshot payload size does not match"));
    }
    let checksum = digest.finalize();
    output.seek(SeekFrom::Start(0))?;
    output.write_all(&header)?;
    output.write_all(&checksum)?;
    checkpoint(BuildPhase::Sync)?;
    output.sync_all()?;
    // Check path identity again at the commit boundary, retaining both sets
    // of handles through the no-replace rename.
    let _publication_pins = source_identity
        .map(|(volume, file_id)| source::pin(source_path, volume, file_id))
        .transpose()?;
    checkpoint(BuildPhase::Publish)?;
    destination.publish(stage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const INPUT: &str = concat!(
        r#"{"scope":3,"generation":7,"root":"C:\\Fixture","volume":"VOLUME","directories":[{"relative":"Test","key":"C:\\FIXTURE\\TEST"}],"rows":2}"#,
        "\n",
        r#"[7,0,"résumé.txt","RÉSUMÉ.TXT","TXT",false,49,null,-9223372036854775808,32,"FILE"]"#,
        "\n",
        r#"[8,0,"Résumé.TXT","RÉSUMÉ.TXT","TXT",false,null,13,null,0,null]"#,
        "\n",
    );

    struct OwnedTestPath {
        directory: std::path::PathBuf,
        path: std::path::PathBuf,
    }

    impl OwnedTestPath {
        fn create() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let directory = std::env::temp_dir().join(format!(
                "reflex-native-snapshot-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&directory).unwrap();
            let path = directory.join("fixture.rcidx");
            Self { directory, path }
        }
    }

    impl Drop for OwnedTestPath {
        fn drop(&mut self) {
            match fs::remove_file(&self.path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => panic!("Fixture file could not be retired: {error}"),
            }
            fs::remove_dir(&self.directory).unwrap();
        }
    }

    #[test]
    fn reopens_exact_rows_and_keeps_mapped_file_read_only() {
        let fixture = OwnedTestPath::create();
        build(&fixture.path, INPUT.as_bytes(), None).unwrap();
        let snapshot = Snapshot::open(&fixture.path, false).unwrap();
        assert_eq!(
            (snapshot.scope(), snapshot.generation(), snapshot.len()),
            (3, 7, 2)
        );
        assert_eq!(snapshot.root(), r"C:\Fixture");
        assert_eq!(snapshot.volume(), Some("VOLUME"));
        assert_eq!(snapshot.observed_utc_ms(), None);
        assert_eq!(snapshot.root_file_id(), None);
        assert_eq!(snapshot.complete_coverage(), None);
        assert_eq!(snapshot.directory_relative(0), "Test");
        let first = snapshot.row(0);
        let second = snapshot.row(1);
        assert_eq!(
            (snapshot.key(0), first.file_id, first.modified),
            ("RÉSUMÉ.TXT", Some("FILE"), Some(i64::MIN))
        );
        assert_eq!(
            (second.id, second.size, second.created),
            (8, None, Some(13))
        );
        assert!(OpenOptions::new().write(true).open(&fixture.path).is_err());
        drop(snapshot);
        assert!(OpenOptions::new().write(true).open(&fixture.path).is_ok());
    }

    #[test]
    fn refuses_interrupted_import_and_corrupt_snapshot() {
        let interrupted = OwnedTestPath::create();
        let (header, _) = INPUT.split_once('\n').unwrap();
        assert!(build(&interrupted.path, header.as_bytes(), None).is_err());
        assert!(Snapshot::open(&interrupted.path, false).is_err());

        let corrupt = OwnedTestPath::create();
        build(&corrupt.path, INPUT.as_bytes(), None).unwrap();
        let original = fs::read(&corrupt.path).unwrap();
        assert_eq!(
            build(&corrupt.path, INPUT.as_bytes(), None)
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&corrupt.path).unwrap(), original);
        let mut bytes = original;
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&corrupt.path, bytes).unwrap();
        assert_eq!(
            Snapshot::open(&corrupt.path, false)
                .err()
                .unwrap()
                .to_string(),
            "Snapshot checksum does not match"
        );
    }

    #[test]
    fn seals_observation_time_without_changing_legacy_root_binding() {
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;

        let source_root = OwnedTestPath::create();
        let directory = OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(&source_root.directory)
            .unwrap();
        let (volume, file_id) = source::identity(&directory).unwrap();
        drop(directory);
        let mut input = serde_json::json!({
            "scope": 3,
            "generation": 7,
            "root": &source_root.directory,
            "volume": format!("{volume:016x}"),
            "root_binding": {
                "file_id": file_id.map(|byte| format!("{byte:02x}")).join(""),
                "coverage": "partial"
            },
            "directories": [],
            "rows": 0
        });
        let legacy = OwnedTestPath::create();
        build(&legacy.path, input.to_string().as_bytes(), None).unwrap();
        let prior = Snapshot::open(&legacy.path, false).unwrap();
        assert_eq!(prior.observed_utc_ms(), None);
        assert_eq!(prior.root_file_id(), Some(file_id));
        assert_eq!(prior.complete_coverage(), Some(false));
        drop(prior);

        input["generation"] = 8.into();
        input["observed_utc_ms"] = 1_767_225_600_000i64.into();
        let current = OwnedTestPath::create();
        refresh(
            &legacy.path,
            &current.path,
            input.to_string().as_bytes(),
            None,
        )
        .unwrap();
        let snapshot = Snapshot::open(&current.path, false).unwrap();
        assert_eq!(snapshot.observed_utc_ms(), Some(1_767_225_600_000));
        assert_eq!(snapshot.root_file_id(), Some(file_id));
        assert_eq!(snapshot.complete_coverage(), Some(false));
        let next = OwnedTestPath::create();
        input["generation"] = 9.into();
        input["observed_utc_ms"] = 1_767_225_599_000i64.into();
        refresh(
            &current.path,
            &next.path,
            input.to_string().as_bytes(),
            None,
        )
        .unwrap();
        assert_eq!(
            Snapshot::open(&next.path, true).unwrap().observed_utc_ms(),
            Some(1_767_225_599_000)
        );
        drop(snapshot);

        let owned = OwnedTestPath::create();
        let token = [7; 16];
        input["managed_token"] = serde_json::json!(token);
        let mut manifest: InputHeader = serde_json::from_value(input.clone()).unwrap();
        assert_eq!(
            manifest.managed_token, None,
            "JSON Lines cannot mint a managed seal"
        );
        manifest.managed_token = Some(token);
        write_snapshot(
            &owned.path,
            manifest,
            std::iter::empty(),
            None,
            None,
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(&fs::read(&owned.path).unwrap()[..8], MANAGED_MAGIC);
        let pinned = Snapshot::open(&owned.path, true).unwrap();
        assert_eq!(pinned.managed_token(), Some(token));
        assert_eq!(pinned.observed_utc_ms(), Some(1_767_225_599_000));
        assert_eq!(
            Snapshot::retire(&owned.path, |_| Ok(()))
                .unwrap_err()
                .raw_os_error(),
            Some(32),
        );
        drop(pinned);
        assert!(Snapshot::retire(&owned.path, |_| Err(invalid("Wrong ownership"))).is_err());
        assert!(owned.path.is_file());
        Snapshot::retire(&owned.path, |snapshot| {
            if snapshot.managed_token() == Some(token) {
                Ok(())
            } else {
                Err(invalid("Wrong ownership"))
            }
        })
        .unwrap();
        assert!(!owned.path.exists());

        let mut bytes = fs::read(&current.path).unwrap();
        assert_eq!(&bytes[..8], OBSERVED_MAGIC);
        bytes[OBSERVED_UTC_OFFSET..OBSERVED_UTC_OFFSET + 8].fill(0);
        fs::write(&current.path, &bytes).unwrap();
        assert_eq!(
            Snapshot::open(&current.path, false)
                .err()
                .unwrap()
                .to_string(),
            "Snapshot checksum does not match"
        );
        let fields = OBSERVED_HEADER_SIZE - CHECKSUM_SIZE;
        let mut digest = Sha256::new();
        digest.update(&bytes[..fields]);
        digest.update(&bytes[OBSERVED_HEADER_SIZE..]);
        bytes[fields..OBSERVED_HEADER_SIZE].copy_from_slice(&digest.finalize());
        fs::write(&current.path, bytes).unwrap();
        assert_eq!(
            Snapshot::open(&current.path, false)
                .err()
                .unwrap()
                .to_string(),
            "Invalid snapshot observation time"
        );

        let invalid = OwnedTestPath::create();
        input["observed_utc_ms"] = (-1).into();
        assert_eq!(
            build(&invalid.path, input.to_string().as_bytes(), None)
                .unwrap_err()
                .to_string(),
            "Invalid snapshot observation time"
        );
        input["observed_utc_ms"] = 1.into();
        input.as_object_mut().unwrap().remove("root_binding");
        assert_eq!(
            build(&invalid.path, input.to_string().as_bytes(), None)
                .unwrap_err()
                .to_string(),
            "Snapshot observation time requires a source binding"
        );
        assert_empty(&invalid);
    }

    #[test]
    fn flushes_sections_at_their_own_offsets_and_seals_after_the_last_row() {
        let rows = IMPORT_BUFFER / ROW_SIZE + 2;
        let mut input = Vec::new();
        writeln!(
            input,
            r#"{{"scope":3,"generation":7,"root":"C:\\Fixture","volume":null,"directories":[{{"relative":"","key":"ROOT"}}],"rows":{rows}}}"#
        )
        .unwrap();
        let suffix = "x".repeat(80);
        let mut last_row = 0;
        for index in 0..rows {
            last_row = input.len();
            writeln!(
                input,
                r#"[{},0,"pretty-{index:05}-{suffix}","key-{index:05}-{suffix}","TXT",false,{index},null,null,32,null]"#,
                index + 1
            )
            .unwrap();
        }

        let fixture = OwnedTestPath::create();
        build(&fixture.path, input.as_slice(), None).unwrap();
        let snapshot = Snapshot::open(&fixture.path, false).unwrap();
        assert_eq!(snapshot.len(), rows);
        for index in [0, IMPORT_BUFFER / 90, IMPORT_BUFFER / ROW_SIZE, rows - 1] {
            assert_eq!(snapshot.key(index), format!("key-{index:05}-{suffix}"));
            let row = snapshot.row(index);
            assert_eq!(row.id, index as i64 + 1);
            assert_eq!(row.name, format!("pretty-{index:05}-{suffix}"));
            assert_eq!(row.size, Some(index as i64));
        }

        let partial = OwnedTestPath::create();
        assert!(build(&partial.path, &input[..last_row], None).is_err());
        assert_empty(&partial);
        build(&partial.path, input.as_slice(), None).unwrap();
        assert_eq!(Snapshot::open(&partial.path, false).unwrap().len(), rows);
    }

    fn assert_empty(fixture: &OwnedTestPath) {
        assert!(!fixture.path.exists());
        assert_eq!(fs::read_dir(&fixture.directory).unwrap().count(), 0);
    }

    #[test]
    fn refuses_storage_budget_before_creation_and_during_import() {
        let control = OwnedTestPath::create();
        build(&control.path, INPUT.as_bytes(), None).unwrap();
        let size = fs::metadata(&control.path).unwrap().len();

        let limited = OwnedTestPath::create();
        for limit in [1, size - 1] {
            let error = build(&limited.path, INPUT.as_bytes(), Some(limit)).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::StorageFull);
            assert_empty(&limited);
        }
        build(&limited.path, INPUT.as_bytes(), Some(size)).unwrap();
        assert_eq!(
            fs::read(&limited.path).unwrap(),
            fs::read(&control.path).unwrap()
        );
        assert_eq!(Snapshot::open(&limited.path, false).unwrap().len(), 2);
    }

    #[test]
    fn disk_full_and_sync_error_do_not_publish() {
        use windows_sys::Win32::Foundation::{ERROR_DISK_FULL, ERROR_WRITE_FAULT};

        let fixture = OwnedTestPath::create();
        for (injected, code) in [
            (BuildPhase::BodyFlush, ERROR_DISK_FULL),
            (BuildPhase::Sync, ERROR_WRITE_FAULT),
        ] {
            let error = build_with(&fixture.path, INPUT.as_bytes(), None, None, |phase| {
                assert!(!fixture.path.exists());
                if phase == injected {
                    return Err(io::Error::from_raw_os_error(code as i32));
                }
                Ok(())
            })
            .unwrap_err();
            assert_eq!(error.raw_os_error(), Some(code as i32));
            assert_empty(&fixture);
        }
        build(&fixture.path, INPUT.as_bytes(), None).unwrap();
        assert_eq!(Snapshot::open(&fixture.path, true).unwrap().len(), 2);
    }

    #[test]
    fn refuses_destination_created_before_publish() {
        let fixture = OwnedTestPath::create();
        let existing = b"independent occupant";
        let result = build_with(&fixture.path, INPUT.as_bytes(), None, None, |phase| {
            assert!(!fixture.path.exists());
            if phase == BuildPhase::Sync {
                fs::write(&fixture.path, existing)?;
            }
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&fixture.path).unwrap(), existing);
        assert_eq!(fs::read_dir(&fixture.directory).unwrap().count(), 1);
    }

    #[test]
    fn hot_lane_and_remap_preserve_rows_and_file_pin() {
        let fixture = OwnedTestPath::create();
        build(&fixture.path, INPUT.as_bytes(), None).unwrap();
        let initial = Snapshot::open(&fixture.path, false).unwrap();
        let remapped = Snapshot::open(&fixture.path, true).unwrap();
        assert_eq!(remapped.key(0), initial.key(0));
        assert_eq!(remapped.key(1), initial.key(1));
        assert_eq!(remapped.row(1).id, initial.row(1).id);
        assert!(OpenOptions::new().write(true).open(&fixture.path).is_err());
    }

    #[test]
    fn rejects_resealed_hot_lane_with_invalid_offsets_or_keys() {
        fn sealed_edit(path: &Path, edit: impl FnOnce(&mut [u8])) {
            let mut bytes = fs::read(path).unwrap();
            edit(&mut bytes);
            let mut hash = Sha256::new();
            let fields = LEGACY_HEADER_SIZE - CHECKSUM_SIZE;
            hash.update(&bytes[..fields]);
            hash.update(&bytes[LEGACY_HEADER_SIZE..]);
            bytes[fields..LEGACY_HEADER_SIZE].copy_from_slice(&hash.finalize());
            fs::write(path, bytes).unwrap();
        }

        let bad_offset = OwnedTestPath::create();
        build(&bad_offset.path, INPUT.as_bytes(), None).unwrap();
        sealed_edit(&bad_offset.path, |bytes| {
            let end = LEGACY_HEADER_SIZE + DIRECTORY_SIZE;
            bytes[end..end + KEY_END_SIZE].copy_from_slice(&u32::MAX.to_le_bytes());
        });
        assert!(Snapshot::open(&bad_offset.path, false).is_err());

        let bad_utf8 = OwnedTestPath::create();
        build(&bad_utf8.path, INPUT.as_bytes(), None).unwrap();
        sealed_edit(&bad_utf8.path, |bytes| *bytes.last_mut().unwrap() = 0xff);
        assert!(Snapshot::open(&bad_utf8.path, false).is_err());

        let bad_order = OwnedTestPath::create();
        build(&bad_order.path, INPUT.as_bytes(), None).unwrap();
        sealed_edit(&bad_order.path, |bytes| *bytes.last_mut().unwrap() = b'A');
        assert!(Snapshot::open(&bad_order.path, true).is_err());
    }
}
