//! The network-path rule: decided from the text alone, so no test here can contact a host.

use dawsha_core::local_path::is_local;
use std::path::Path;

fn local(text: &str) -> bool {
    is_local(Path::new(text))
}

#[test]
fn network_and_device_paths_are_refused_with_any_mix_of_slashes() {
    for text in [
        r"\\host\share",
        "//host/share",
        r"\/host\share",
        r"/\host/share",
        r"\\?\UNC\host\share",
        "//?/UNC/host/share",
        r"\\.\PhysicalDrive0",
        "//./pipe/name",
        r"\??\C:\file",
        "/??/UNC/host/share",
        r"\\?\Volume{0000}\file",
        r"\\?\GLOBALROOT\Device\Mup\host\share",
        r"\\?\C:\..\UNC\host\share",
        "//?/C:/a/../../UNC/host/share",
        r"\\",
        r"\\?\",
        r"\\host\مشروع",
    ] {
        assert!(!local(text), "{text} must be refused");
    }
}

#[test]
fn drive_relative_and_verbatim_drive_paths_are_local() {
    for text in [
        r"C:\work\app",
        "c:/work/app",
        r"\\?\C:\work\app",
        "//?/D:/work",
        r"\\?\C:",
        r"C:file.txt",
        r"\work\app",
        "/home/me/app",
        r"..\..\.git",
        "../..",
        "packages/api",
        r"C:\work\مشروع\ملف.txt",
        "",
    ] {
        assert!(local(text), "{text} must be allowed");
    }
}
