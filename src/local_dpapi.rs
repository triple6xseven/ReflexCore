//! Current-user protection only. Media history retains its original null entropy.
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{LocalFree, HLOCAL},
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    },
};

pub(crate) fn protect(
    input: &[u8],
    encrypt: bool,
    entropy: Option<&[u8]>,
    limit: usize,
) -> Option<Vec<u8>> {
    let blob = |bytes: &[u8]| CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    if limit > u32::MAX as usize
        || input.is_empty()
        || input.len() > limit
        || entropy.is_some_and(|s| s.is_empty() || s.len() > limit)
    {
        return None;
    }
    let data = blob(input);
    let extra = entropy.map(blob);
    let context = extra.as_ref().map(std::ptr::from_ref);
    let mut result = CRYPT_INTEGER_BLOB::default();
    // Both borrowed buffers live through the synchronous call. The output
    // belongs to LocalAlloc. Never display a prompt from a worker.
    unsafe {
        if encrypt {
            CryptProtectData(
                &data,
                PCWSTR::null(),
                context,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut result,
            )
        } else {
            CryptUnprotectData(
                &data,
                None,
                context,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut result,
            )
        }
        .ok()?;
        if result.pbData.is_null() {
            return None;
        }
        let length = result.cbData as usize;
        let bytes = (length > 0 && length <= limit)
            .then(|| std::slice::from_raw_parts(result.pbData, length).to_vec());
        let _ = LocalFree(Some(HLOCAL(result.pbData.cast())));
        bytes
    }
}
