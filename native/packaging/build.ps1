# Builds the Dawsha Native preview: release binaries, a portable zip and the per-user installer.
# Usage (from native/): pwsh packaging/build.ps1. The version comes from Cargo.toml; CARGO_TARGET_DIR is honoured.
$ErrorActionPreference = "Stop"
$native = Split-Path $PSScriptRoot -Parent
Push-Location $native
try {
  $manifest = Get-Content (Join-Path $native "Cargo.toml") -Raw
  if ($manifest -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') { throw "no workspace version in Cargo.toml" }
  $Version = $Matches[1]
  $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $native "target" }
  $feed = "$target\release\request-feed"
  dotnet publish (Join-Path $native "..\tools\RequestFeed\RequestFeed.csproj") -c Release -o $feed --nologo
  if ($LASTEXITCODE -ne 0) { throw "dotnet publish for request-feed failed" }
  cargo build --release -p dawsha-desktop -p dawsha-supervisor -p dawsha-cli
  if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
  $dist = "$target\dist"
  New-Item -ItemType Directory -Force $dist | Out-Null
  # The empty marker makes the unzipped copy portable: its data stays in data\ beside it.
  $marker = "$dist\portable.txt"
  Set-Content -NoNewline -Path $marker -Value ""
  $zip = "$dist\Dawsha-Native-Preview-$Version-portable.zip"
  Compress-Archive -Force -Path "$target\release\dawsha-native.exe", "$target\release\dawsha-supervisor.exe", "$target\release\dawsha.exe", "$target\release\request-feed", $marker -DestinationPath $zip
  Remove-Item $marker
  $nsis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
  if (-not $nsis) {
    $nsis = @("${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:ProgramFiles\NSIS\makensis.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
  }
  if (-not $nsis) {
    $nsis = Get-ChildItem "$env:LOCALAPPDATA\electron-builder\Cache" -Recurse -Filter makensis.exe -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
  }
  if (-not $nsis) { throw "makensis not found (install NSIS)" }
  # The uninstaller removes these files one by one, so nothing a person put beside them goes with them.
  $files = @(Get-ChildItem $feed -Recurse -File | ForEach-Object { 'Delete "$INSTDIR\request-feed\' + $_.FullName.Substring($feed.Length + 1) + '"' })
  $folders = @(Get-ChildItem $feed -Recurse -Directory | Sort-Object { $_.FullName.Length } -Descending | ForEach-Object { 'RMDir "$INSTDIR\request-feed\' + $_.FullName.Substring($feed.Length + 1) + '"' })
  Set-Content -Encoding utf8BOM -Path (Join-Path $dist "uninstall-feed.nsh") -Value ($files + $folders + 'RMDir "$INSTDIR\request-feed"')
  & $nsis /V2 "/DVERSION=$Version" "/DTARGET=$target" "/DOUTDIR=$dist" (Join-Path $PSScriptRoot "installer.nsi")
  if ($LASTEXITCODE -ne 0) { throw "makensis failed" }
  # The window's update check downloads <installer>.sha256 beside the installer and refuses a mismatch.
  Get-ChildItem $dist -File | Where-Object { $_.Extension -in ".exe", ".zip" -and $_.Name.Contains($Version) } | ForEach-Object {
    $hash = (Get-FileHash -Algorithm SHA256 $_.FullName).Hash.ToLowerInvariant()
    Set-Content -NoNewline -Encoding ascii -Path "$($_.FullName).sha256" -Value "$hash  $($_.Name)"
  }
  Get-ChildItem $dist | ForEach-Object { "{0}  {1:N1} MiB" -f $_.Name, ($_.Length / 1MB) }
} finally { Pop-Location }
