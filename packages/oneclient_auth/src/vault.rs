//! Keeps the saved sign-ins unreadable to anyone but this Windows user. Other systems have no
//! equivalent that works without a prompt, so there the file is only restricted to its owner

use serde::{Deserialize, Serialize};

/// What the accounts file holds once it is encrypted
#[derive(Serialize, Deserialize)]
pub(crate) struct Sealed {
    /// Base64 of the encrypted JSON
    protected: String,
}

/// `None` when this system cannot encrypt it
pub(crate) fn seal(plain: &[u8]) -> Option<Sealed> {
    use base64::Engine;

    let protected = os::protect(plain)?;
    Some(Sealed {
        protected: base64::engine::general_purpose::STANDARD.encode(protected),
    })
}

/// The JSON inside `stored`, whether or not it was encrypted. `None` when it belongs to another
/// Windows user or another PC
pub(crate) fn open(stored: Vec<u8>) -> Option<Vec<u8>> {
    use base64::Engine;

    let Ok(sealed) = serde_json::from_slice::<Sealed>(&stored) else {
        return Some(stored);
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(sealed.protected)
        .ok()?;
    os::unprotect(&bytes)
}

#[cfg(all(test, windows))]
pub(crate) use os::protect;
#[cfg(windows)]
pub(crate) use os::unprotect;

#[cfg(windows)]
mod os {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };

    pub(crate) fn protect(plain: &[u8]) -> Option<Vec<u8>> {
        let input = blob(plain)?;
        let mut output = CRYPT_INTEGER_BLOB::default();
        // SAFETY: `input` points at `plain`, which outlives the call and is only read, and
        // `output` is filled in by the call when it succeeds
        let done = unsafe {
            CryptProtectData(
                &raw const input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &raw mut output,
            )
        };
        (done != 0).then(|| take(output))
    }

    pub(crate) fn unprotect(protected: &[u8]) -> Option<Vec<u8>> {
        let input = blob(protected)?;
        let mut output = CRYPT_INTEGER_BLOB::default();
        // SAFETY: as in `protect`
        let done = unsafe {
            CryptUnprotectData(
                &raw const input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &raw mut output,
            )
        };
        (done != 0).then(|| take(output))
    }

    fn blob(bytes: &[u8]) -> Option<CRYPT_INTEGER_BLOB> {
        Some(CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(bytes.len()).ok()?,
            pbData: bytes.as_ptr().cast_mut(),
        })
    }

    fn take(output: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        if output.pbData.is_null() {
            return Vec::new();
        }
        // SAFETY: Windows allocated `cbData` bytes at `pbData` for us and nothing else frees them
        unsafe {
            let bytes =
                std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
            LocalFree(output.pbData.cast());
            bytes
        }
    }
}

#[cfg(not(windows))]
mod os {
    pub(super) fn protect(_: &[u8]) -> Option<Vec<u8>> {
        None
    }

    pub(super) fn unprotect(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unencrypted_file_from_an_older_build_still_opens() {
        let plain = br#"{"users":{},"default_user":null}"#.to_vec();
        assert_eq!(open(plain.clone()), Some(plain));
    }

    #[cfg(windows)]
    #[test]
    fn sealed_sign_ins_come_back_whole_and_hide_the_token() {
        let plain = br#"{"refresh_token":"a-secret"}"#;
        let stored = serde_json::to_vec(&seal(plain).unwrap()).unwrap();
        assert!(!String::from_utf8_lossy(&stored).contains("a-secret"));
        assert_eq!(open(stored), Some(plain.to_vec()));
    }

    #[cfg(windows)]
    #[test]
    fn a_damaged_file_is_refused() {
        let mut sealed = seal(b"{}").unwrap();
        sealed.protected.replace_range(40..44, "AAAA");
        assert_eq!(open(serde_json::to_vec(&sealed).unwrap()), None);
    }
}
