//! Plays a short sound that is already in memory.

/// Starts playing a WAV file held in memory and returns at once.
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

/// Starts playing a WAV file held in memory and returns at once.
#[cfg(target_os = "macos")]
pub fn play_wav(wav: &'static [u8]) {
    use objc2::AnyThread;
    use objc2_app_kit::NSSound;
    use objc2_foundation::NSData;
    // A sound stops when it is let go, so a thread keeps it until it has ended.
    std::thread::spawn(move || {
        let data = NSData::with_bytes(wav);
        let Some(sound) = NSSound::initWithData(NSSound::alloc(), &data) else {
            return;
        };
        if sound.play() {
            let length = std::time::Duration::try_from_secs_f64(sound.duration());
            std::thread::sleep(length.unwrap_or_default().min(LONGEST) + TAIL);
        }
    });
}

/// The longest a sound is kept.
#[cfg(target_os = "macos")]
const LONGEST: std::time::Duration = std::time::Duration::from_secs(10);
/// What the speaker may still have to play when the length is over.
#[cfg(target_os = "macos")]
const TAIL: std::time::Duration = std::time::Duration::from_millis(300);

/// On other platforms nothing is heard.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn play_wav(_wav: &'static [u8]) {}
