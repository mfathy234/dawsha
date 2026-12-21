//! macOS marks downloads as quarantined and refuses to run them unsigned; after the checksum passes the mark is removed (toolchain/quarantine.ts).

use std::path::Path;
use std::process::Command;

/// Runs an external tool with arguments.
pub type Xattr = dyn Fn(&str, &[String]) + Send + Sync;

/// Runs `/usr/bin/xattr` through the system, ignoring its outcome.
pub fn system_xattr(file: &str, args: &[String]) {
    let _ = Command::new(file).args(args).status();
}

/// Clears the quarantine mark on macOS only; other systems do nothing.
pub fn clear_quarantine(dir: &Path, platform: &str, exec: &Xattr) {
    if platform != "darwin" {
        return;
    }
    let args = vec![
        "-dr".to_string(),
        "com.apple.quarantine".to_string(),
        dir.to_string_lossy().to_string(),
    ];
    exec("/usr/bin/xattr", &args);
}
