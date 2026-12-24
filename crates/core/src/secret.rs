//! Encrypts what is stored for the current user of the computer: with DPAPI on Windows, on a Mac
//! with a random key that the login keychain keeps.

use std::io;
use zeroize::Zeroizing;

#[cfg(windows)]
mod system {
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr().cast_mut() }
    }

    /// Copies what the system allocated, then wipes and frees it.
    unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Zeroizing<Vec<u8>> {
        // SAFETY: the system filled `out` with a buffer of this length, which nobody else has.
        unsafe {
            let bytes = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
            let copy = Zeroizing::new(bytes.to_vec());
            for b in bytes {
                std::ptr::write_volatile(b, 0);
            }
            LocalFree(out.pbData.cast());
            copy
        }
    }

    pub fn protect(plain: &[u8], purpose: &str) -> io::Result<Vec<u8>> {
        let (data, entropy) = (blob(plain), blob(purpose.as_bytes()));
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
        // SAFETY: both inputs outlive the call, which doesn't write to them.
        unsafe {
            if CryptProtectData(&data, null(), &entropy, null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(take(out).to_vec())
        }
    }

    pub fn unprotect(sealed: &[u8], purpose: &str) -> io::Result<Zeroizing<Vec<u8>>> {
        let (data, entropy) = (blob(sealed), blob(purpose.as_bytes()));
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
        // SAFETY: as above.
        unsafe {
            if CryptUnprotectData(&data, null_mut(), &entropy, null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(take(out))
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    use crate::brand;
    use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
    use ring::rand::{SecureRandom, SystemRandom};
    use security_framework::passwords::{get_generic_password, set_generic_password};

    const NOT_FOUND: i32 = -25300;

    fn other(e: impl std::fmt::Debug) -> io::Error {
        io::Error::other(format!("{e:?}"))
    }

    fn key(create: bool) -> io::Result<LessSafeKey> {
        let bytes = match get_generic_password(brand::DATA_DIR, "storage") {
            Ok(bytes) => Zeroizing::new(bytes),
            Err(e) if create && e.code() == NOT_FOUND => {
                let mut fresh = Zeroizing::new(vec![0; 32]);
                SystemRandom::new().fill(&mut fresh).map_err(other)?;
                set_generic_password(brand::DATA_DIR, "storage", &fresh).map_err(other)?;
                fresh
            }
            Err(e) => return Err(other(e)),
        };
        UnboundKey::new(&AES_256_GCM, &bytes).map(LessSafeKey::new).map_err(other)
    }

    pub fn protect(plain: &[u8], purpose: &str) -> io::Result<Vec<u8>> {
        let mut nonce = [0; NONCE_LEN];
        SystemRandom::new().fill(&mut nonce).map_err(other)?;
        let mut sealed = plain.to_vec();
        key(true)?.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(purpose), &mut sealed).map_err(other)?;
        Ok([&nonce[..], &sealed].concat())
    }

    pub fn unprotect(sealed: &[u8], purpose: &str) -> io::Result<Zeroizing<Vec<u8>>> {
        let (nonce, body) = sealed.split_at_checked(NONCE_LEN).ok_or(io::ErrorKind::InvalidData)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(other)?;
        let mut body = Zeroizing::new(body.to_vec());
        let len = key(false)?.open_in_place(nonce, Aad::from(purpose), &mut body).map_err(other)?.len();
        body.truncate(len);
        Ok(body)
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    use super::*;

    pub fn protect(_: &[u8], _: &str) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn unprotect(_: &[u8], _: &str) -> io::Result<Zeroizing<Vec<u8>>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// `purpose` has to be the same for both ways, so that one stored secret can't pass for another.
pub use system::{protect, unprotect};

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_purpose_opens_it() {
        let sealed = protect(b"made-up secret", "test").unwrap();
        assert!(!sealed.windows(7).any(|w| w == b"made-up"));
        assert_eq!(unprotect(&sealed, "test").unwrap().as_slice(), b"made-up secret");
        assert!(unprotect(&sealed, "other").is_err());
        assert!(unprotect(b"damaged", "test").is_err());
    }
}
