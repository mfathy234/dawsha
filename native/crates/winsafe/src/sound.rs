//! Plays a short sound that is already in memory.

/// Starts playing a WAV file held in memory and returns at once. On other platforms nothing is heard.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn play_wav(wav: &'static [u8]) {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

    // SAFETY: With SND_MEMORY the name points at the WAV bytes, which live for the whole program, so they are
    // still there while the sound plays.
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr().cast()),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

#[cfg(not(windows))]
pub fn play_wav(_wav: &'static [u8]) {}
