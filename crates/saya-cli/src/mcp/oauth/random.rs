//! The operating system's random bytes, for the two values a sign-in must not
//! be able to guess: the PKCE verifier and the `state` that ties a browser
//! redirect to the login that started it.
//!
//! There is no random-number crate in this tree and none is added for this: the
//! kernel's source is read directly. A source that cannot be read is an error —
//! never a fallback to something predictable, because a guessable verifier or
//! state would make the whole flow decorative.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// Fills `buffer` from the OS, or refuses.
#[cfg(unix)]
pub(super) fn fill(buffer: &mut [u8]) -> Result<(), String> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(buffer))
        .map_err(|_| "the system's random source could not be read".to_owned())
}

/// Fills `buffer` from the OS, or refuses.
#[cfg(windows)]
pub(super) fn fill(buffer: &mut [u8]) -> Result<(), String> {
    // `RtlGenRandom`, exported by advapi32 as `SystemFunction036`: the call a
    // standard library's own random seeding has long used, with no import
    // library beyond what every Windows build already links.
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn SystemFunction036(buffer: *mut u8, length: u32) -> u8;
    }
    for chunk in buffer.chunks_mut(u32::MAX as usize) {
        let length = u32::try_from(chunk.len()).unwrap_or(u32::MAX);
        // SAFETY: `chunk` is a valid, exclusively borrowed region of `length`
        // bytes, which is all the call writes.
        let filled = unsafe { SystemFunction036(chunk.as_mut_ptr(), length) };
        if filled == 0 {
            return Err("the system's random source failed".to_owned());
        }
    }
    Ok(())
}

/// `bytes` random bytes, base64url without padding.
pub(super) fn token(bytes: usize) -> Result<String, String> {
    let mut buffer = vec![0u8; bytes];
    fill(&mut buffer)?;
    Ok(URL_SAFE_NO_PAD.encode(buffer))
}
