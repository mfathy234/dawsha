import type { ToolchainId } from '../../shared/debug'

export type ArchiveKind = 'zip' | 'tgz'

export interface Artifact {
  url: string
  sha256: string
  size: number
  kind: ArchiveKind
  /** Only entries under this folder of the archive are kept, and the folder is removed from their paths. */
  root: string
}

export interface ToolSpec {
  id: ToolchainId
  label: string
  version: string
  /** Folder under userData/toolchain. */
  folder: string
  /** A platform key (win32-x64) or `any` for an archive that holds every platform. */
  artifacts: Record<string, Artifact>
  /** The file to start, relative to the install folder (a platform key can override). */
  entry: Record<string, string>
  note?: string
}

const GITHUB = 'https://github.com'

/**
 * Versions and SHA-256 sums are pinned here and checked before anything is extracted. Never add vsdbg: its licence forbids use outside Microsoft's own editors.
 * SharpDbg ships only as a NuGet .NET tool (no GitHub release); 0.1.17 is the last version built for .NET 10, later ones need the .NET 11 runtime.
 */
export const TOOLS: Record<ToolchainId, ToolSpec> = {
  sharpdbg: {
    id: 'sharpdbg',
    label: '.NET debugger (SharpDbg)',
    version: '0.1.17',
    folder: 'sharpdbg',
    artifacts: {
      any: {
        url: 'https://api.nuget.org/v3-flatcontainer/sharpdbg.cli/0.1.17/sharpdbg.cli.0.1.17.nupkg',
        sha256: '549fe48fd42dd00af1ab923c2a9d617502dddd1b6461c6dbdbd641561e961309',
        size: 7951923,
        kind: 'zip',
        root: 'tools/net10.0/any/'
      }
    },
    entry: { any: 'SharpDbg.Cli.dll' },
    note: 'Needs the .NET 10 (or newer) runtime.'
  },
  netcoredbg: {
    id: 'netcoredbg',
    label: '.NET debugger (netcoredbg)',
    version: '3.2.0-1092',
    folder: 'netcoredbg',
    artifacts: {
      'win32-x64': { url: `${GITHUB}/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-win64.zip`, sha256: '3c410a45fa502415203a94fcb88654af65bf8e3dac158a5527a722e7a6b9274a', size: 3524161, kind: 'zip', root: 'netcoredbg/' },
      'linux-x64': { url: `${GITHUB}/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-linux-amd64.tar.gz`, sha256: '080eb3b2d2152465f599d3b33d1ee6e747794e11cc0a3773ec689f5e5f2c5afa', size: 3510717, kind: 'tgz', root: 'netcoredbg/' },
      'linux-arm64': { url: `${GITHUB}/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-linux-arm64.tar.gz`, sha256: '065ff49badec8a695dbea2de6ab6a330c774a191e426a217ab8cc05250627ccb', size: 3424271, kind: 'tgz', root: 'netcoredbg/' },
      'darwin-arm64': { url: `${GITHUB}/Samsung/netcoredbg/releases/download/3.2.0-1092/netcoredbg-osx-arm64.zip`, sha256: 'f4fa33b3ff874910cc184b4bb3b9c56d0abdf5c6521cee0b144d7c6e4a6e59ea', size: 3389504, kind: 'zip', root: 'netcoredbg/' }
    },
    entry: { 'win32-x64': 'netcoredbg.exe', 'linux-x64': 'netcoredbg', 'linux-arm64': 'netcoredbg', 'darwin-arm64': 'netcoredbg' }
  },
  'js-debug': {
    id: 'js-debug',
    label: 'Node debugger (js-debug)',
    version: '1.151.0',
    folder: 'js-debug',
    artifacts: {
      any: { url: `${GITHUB}/microsoft/vscode-js-debug/releases/download/v1.151.0/js-debug-dap-v1.151.0.tar.gz`, sha256: 'e106f4b93e28240a6d02587709c9b243b866f0fa4a2db3fc44d6e7f69bef27d4', size: 1265567, kind: 'tgz', root: 'js-debug/' }
    },
    entry: { any: 'src/dapDebugServer.js' }
  },
  debugpy: {
    id: 'debugpy',
    label: 'Python debugger (debugpy)',
    version: '1.8.22',
    folder: 'debugpy',
    artifacts: {
      any: {
        url: 'https://files.pythonhosted.org/packages/56/3d/c7dc9f35bc9e22cdb53679f844bee40fd5cff871862f60595869a433400d/debugpy-1.8.22-py2.py3-none-any.whl',
        sha256: 'a9e9d3550e15ca479c59333e90845029190531f0cacfedab3b815a57bd913947',
        size: 5374857,
        kind: 'zip',
        root: ''
      }
    },
    entry: { any: 'debugpy/__init__.py' }
  }
}

export const platformKey = (platform: string = process.platform, arch: string = process.arch): string => `${platform}-${arch}`

export function artifactFor(spec: ToolSpec, key: string = platformKey()): { artifact: Artifact; entry: string } | null {
  const artifact = spec.artifacts[key] ?? spec.artifacts.any
  const entry = spec.entry[key] ?? spec.entry.any
  return artifact && entry ? { artifact, entry } : null
}
