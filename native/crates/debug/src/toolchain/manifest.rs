//! The pinned debugger downloads: versions, URLs and SHA-256 sums checked before anything is extracted.

use crate::model::ToolchainId;

/// How an archive is packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    Tgz,
}

/// One pinned archive, as written in the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactSpec {
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
    pub kind: ArchiveKind,
    /// Only entries under this folder of the archive are kept, and the folder is removed from their paths.
    pub root: &'static str,
}

/// One installable debugger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSpec {
    pub id: ToolchainId,
    pub label: &'static str,
    pub version: &'static str,
    /// Folder under the toolchain data folder.
    pub folder: &'static str,
    /// Platform key (`win32-x64`) or `any` for an archive that holds every platform.
    pub artifacts: &'static [(&'static str, ArtifactSpec)],
    /// The file to start, relative to the install folder.
    pub entry: &'static [(&'static str, &'static str)],
    pub note: Option<&'static str>,
}

/// Every tool Dawsha can install. vsdbg is never listed: its licence forbids use outside Microsoft's own editors.
pub const TOOLS: [ToolSpec; 4] = [
    ToolSpec {
        id: ToolchainId::SharpDbg,
        label: ".NET debugger (SharpDbg)",
        version: "0.1.17",
        folder: "sharpdbg",
        artifacts: &[("any", ArtifactSpec {
            url: "https://api.nuget.org/v3-flatcontainer/sharpdbg.cli/0.1.17/sharpdbg.cli.0.1.17.nupkg",
            sha256: "549fe48fd42dd00af1ab923c2a9d617502dddd1b6461c6dbdbd641561e961309",
            size: 7951923,
            kind: ArchiveKind::Zip,
            root: "tools/net10.0/any/",
        })],
        entry: &[("any", "SharpDbg.Cli.dll")],
        note: Some("Needs the .NET 10 (or newer) runtime."),
    },
    ToolSpec {
        id: ToolchainId::NetCoreDbg,
        label: ".NET debugger (netcoredbg)",
        version: "3.2.0-1092",
        folder: "netcoredbg",
        artifacts: &[
            ("win32-x64", ArtifactSpec { url: "https://github.com/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-win64.zip", sha256: "3c410a45fa502415203a94fcb88654af65bf8e3dac158a5527a722e7a6b9274a", size: 3524161, kind: ArchiveKind::Zip, root: "netcoredbg/" }),
            ("linux-x64", ArtifactSpec { url: "https://github.com/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-linux-amd64.tar.gz", sha256: "080eb3b2d2152465f599d3b33d1ee6e747794e11cc0a3773ec689f5e5f2c5afa", size: 3510717, kind: ArchiveKind::Tgz, root: "netcoredbg/" }),
            ("linux-arm64", ArtifactSpec { url: "https://github.com/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-linux-arm64.tar.gz", sha256: "065ff49badec8a695dbea2de6ab6a330c774a191e426a217ab8cc05250627ccb", size: 3424271, kind: ArchiveKind::Tgz, root: "netcoredbg/" }),
            // Samsung builds no newer one for Intel Macs; see `spec_on`.
            ("darwin-x64", ArtifactSpec { url: "https://github.com/Samsung/netcoredbg/releases/download/3.1.3-1062/netcoredbg-osx-amd64.tar.gz", sha256: "49459b066836b6a452f418501d7ecab57bcd7e60d8464faac21ff70b496b8634", size: 3479468, kind: ArchiveKind::Tgz, root: "netcoredbg/" }),
            ("darwin-arm64", ArtifactSpec { url: "https://github.com/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-osx-arm64.zip", sha256: "f4fa33b3ff874910cc184b4bb3b9c56d0abdf5c6521cee0b144d7c6e4a6e59ea", size: 3389504, kind: ArchiveKind::Zip, root: "netcoredbg/" }),
        ],
        entry: &[("win32-x64", "netcoredbg.exe"), ("linux-x64", "netcoredbg"), ("linux-arm64", "netcoredbg"), ("darwin-x64", "netcoredbg"), ("darwin-arm64", "netcoredbg")],
        note: None,
    },
    ToolSpec {
        id: ToolchainId::JsDebug,
        label: "Node debugger (js-debug)",
        version: "1.151.0",
        folder: "js-debug",
        artifacts: &[("any", ArtifactSpec {
            url: "https://github.com/microsoft/vscode-js-debug/releases/download/v1.151.0/js-debug-dap-v1.151.0.tar.gz",
            sha256: "e106f4b93e28240a6d02587709c9b243b866f0fa4a2db3fc44d6e7f69bef27d4",
            size: 1265567,
            kind: ArchiveKind::Tgz,
            root: "js-debug/",
        })],
        entry: &[("any", "src/dapDebugServer.js")],
        note: None,
    },
    ToolSpec {
        id: ToolchainId::DebugPy,
        label: "Python debugger (debugpy)",
        version: "1.8.22",
        folder: "debugpy",
        artifacts: &[("any", ArtifactSpec {
            url: "https://files.pythonhosted.org/packages/56/3d/c7dc9f35bc9e22cdb53679f844bee40fd5cff871862f60595869a433400d/debugpy-1.8.22-py2.py3-none-any.whl",
            sha256: "a9e9d3550e15ca479c59333e90845029190531f0cacfedab3b815a57bd913947",
            size: 5374857,
            kind: ArchiveKind::Zip,
            root: "",
        })],
        entry: &[("any", "debugpy/__init__.py")],
        note: None,
    },
];

/// The spec of a tool.
pub fn spec_of(id: ToolchainId) -> &'static ToolSpec {
    TOOLS.iter().find(|spec| spec.id == id).unwrap_or(&TOOLS[0])
}

/// The spec of a tool on a platform, with the version its archive there really holds.
pub fn spec_on(id: ToolchainId, key: &str) -> ToolSpec {
    let mut spec = spec_of(id).clone();
    if id == ToolchainId::NetCoreDbg && key == "darwin-x64" {
        spec.version = "3.1.3-1062";
    }
    spec
}

/// This system as the manifest names it: `win32`, `darwin` or `linux`.
pub fn this_platform() -> &'static str {
    match std::env::consts::OS {
        "windows" => "win32",
        "macos" => "darwin",
        other => other,
    }
}

/// This build's processor as the manifest names it: `x64` or `arm64`.
pub fn this_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    }
}

/// The platform key of this build, `win32-x64` style.
pub fn platform_key(platform: &str, arch: &str) -> String {
    format!("{platform}-{arch}")
}

/// The archive and entry file a tool uses on a platform, preferring the platform's own artifact over `any`.
pub fn artifact_for(spec: &ToolSpec, key: &str) -> Option<(Artifact, &'static str)> {
    let find = |name: &str| {
        spec.artifacts
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, artifact)| artifact.owned())
    };
    let artifact = find(key).or_else(|| find("any"))?;
    let entry = spec
        .entry
        .iter()
        .find(|(k, _)| *k == key)
        .or_else(|| spec.entry.iter().find(|(k, _)| *k == "any"))
        .map(|(_, entry)| *entry)?;
    Some((artifact, entry))
}

impl ArtifactSpec {
    /// The archive as an owned value, which the installer and the test override both use.
    pub fn owned(&self) -> Artifact {
        Artifact {
            url: self.url.to_string(),
            sha256: self.sha256.to_string(),
            size: self.size,
            kind: self.kind,
            root: self.root.to_string(),
        }
    }
}

/// An archive to download and unpack: where it is, its pinned sum and size, its packing and the folder to keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub kind: ArchiveKind,
    /// Only entries under this folder of the archive are kept, and the folder is removed from their paths.
    pub root: String,
}
