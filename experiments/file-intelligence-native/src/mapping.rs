use std::fs::File;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::ptr::NonNull;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS,
    PAGE_READONLY,
};

pub(crate) struct ReadView {
    address: NonNull<u8>,
    len: usize,
    _file: File,
}

impl ReadView {
    pub(crate) fn new(file: File, len: usize) -> io::Result<Self> {
        // The caller opens the file with read sharing only. Keeping that handle
        // live excludes ordinary writers and replacement for this view's lifetime.
        unsafe {
            let mapping = CreateFileMappingW(
                file.as_raw_handle(),
                std::ptr::null(),
                PAGE_READONLY,
                0,
                0,
                std::ptr::null(),
            );
            if mapping.is_null() {
                return Err(io::Error::last_os_error());
            }
            let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, len);
            let error = io::Error::last_os_error();
            CloseHandle(mapping);
            let address = NonNull::new(view.Value.cast()).ok_or(error)?;
            Ok(Self {
                address,
                len,
                _file: file,
            })
        }
    }

    pub(crate) fn remap(&mut self) -> io::Result<()> {
        // Keep the original open-file identity pinned. A new view does not
        // inherit process residency from the validation pass.
        let replacement = Self::new(self._file.try_clone()?, self.len)?;
        *self = replacement;
        Ok(())
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        // The read-only mapping covers exactly len bytes, and Drop cannot run
        // while a slice tied to this view's lifetime is still borrowed.
        unsafe { std::slice::from_raw_parts(self.address.as_ptr(), self.len) }
    }
}

impl Drop for ReadView {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.address.as_ptr().cast(),
            });
        }
    }
}
