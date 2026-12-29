//! Random bytes from the system, for ids and nonces.

use std::io;

/// Fills `bytes`. Callers have an answer of their own for a failure, which
/// only a broken system gives.
#[cfg(unix)]
pub(crate) fn fill(bytes: &mut [u8]) -> io::Result<()> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")?.read_exact(bytes)
}
#[cfg(windows)]
pub(crate) fn fill(bytes: &mut [u8]) -> io::Result<()> {
    use windows_sys::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    let len = u32::try_from(bytes.len()).map_err(io::Error::other)?;
    // SAFETY: `bytes` is writable for `len`; the flag asks for no algorithm.
    match unsafe { BCryptGenRandom(std::ptr::null_mut(), bytes.as_mut_ptr(), len, BCRYPT_USE_SYSTEM_PREFERRED_RNG) } {
        0 => Ok(()),
        status => Err(io::Error::other(format!("BCryptGenRandom failed: {status:#x}"))),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn random_bytes_differ_each_time() {
        let draw = || {
            let mut bytes = [0; 16];
            super::fill(&mut bytes).unwrap();
            bytes
        };
        let (first, second) = (draw(), draw());
        assert!(first != [0; 16] && first != second);
    }
}
