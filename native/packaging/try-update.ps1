# Tries the whole move from Dawsha 1 to Dawsha 2 with the real programs: install 1.16.6, update it the way its own
# updater does, remove Dawsha 1, update again, remove Dawsha 2. Only for a throw-away GitHub machine, because it
# removes what is installed.
# Usage (from native/, after build.ps1): pwsh packaging/try-update.ps1 -Old <Dawsha-Setup-1.16.6.exe> -New <Dawsha-Setup-2.x.exe>
param(
  [Parameter(Mandatory = $true)][string]$Old,
  [Parameter(Mandatory = $true)][string]$New
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
  throw 'This removes the installed Dawsha. It only runs on a machine GitHub throws away.'
}

$one = "$env:LOCALAPPDATA\Programs\Dawsha"
$two = "$env:LOCALAPPDATA\Programs\NativeDawsha"
$menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$data = @("$env:APPDATA\Dawsha\try-update.txt", "$env:LOCALAPPDATA\DawshaNative\try-update.txt")
$uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'

function Confirm-That([string]$What, [scriptblock]$Check) {
  # An uninstaller hands over to a copy of itself, so its work may end a little after it returns.
  for ($i = 0; $i -lt 60; $i++) {
    if (& $Check) { "ok: $What"; return }
    Start-Sleep -Milliseconds 500
  }
  throw "failed: $What"
}
function Get-Names { @(Get-ItemProperty "$uninstall\*" -ErrorAction SilentlyContinue | Where-Object DisplayName -like 'Dawsha*' | ForEach-Object DisplayName) }
function Get-Shortcuts { @(Get-ChildItem $menu -Recurse -Filter 'Dawsha*.lnk' | ForEach-Object BaseName | Sort-Object) }

Start-Process $Old -ArgumentList '/S' -Wait
Confirm-That 'Dawsha 1 is installed' { Test-Path "$one\Dawsha.exe" }
foreach ($file in $data) {
  New-Item -ItemType Directory -Force (Split-Path $file) | Out-Null
  Set-Content $file 'kept'
}

Start-Process $New -ArgumentList '--updated', '/S' -Wait
Confirm-That 'Dawsha 2 is installed' { (Test-Path "$two\dawsha-native.exe") -and (Test-Path "$two\dawsha-supervisor.exe") }
Confirm-That 'Dawsha 1 is still there' { Test-Path "$one\Dawsha.exe" }
Confirm-That 'no window was opened while quitting' { -not (Get-Process dawsha-native -ErrorAction SilentlyContinue) }
Confirm-That 'the first window will list what can be brought over' { Test-Path "$two\from-dawsha-1" }
# Dawsha 1's uninstaller ends every program whose path begins with its folder's text.
Confirm-That 'Dawsha 1 cannot end Dawsha 2' { -not $two.StartsWith($one, [StringComparison]::OrdinalIgnoreCase) }
Confirm-That 'each has its own shortcut' { ((Get-Shortcuts) -join ',') -eq 'Dawsha,Dawsha 2' }

Start-Process "$one\Uninstall Dawsha.exe" -ArgumentList '/currentuser', '/S' -Wait
Confirm-That 'Dawsha 1 is gone' { -not (Test-Path "$one\Dawsha.exe") }
Confirm-That 'Dawsha 2 is untouched' { (Test-Path "$two\dawsha-native.exe") -and (Test-Path "$two\Uninstall.exe") }
Confirm-That 'both data folders are kept' { @($data | Where-Object { Test-Path $_ }).Count -eq 2 }

Start-Process $New -ArgumentList '--updated', '/S' -Wait
Confirm-That 'one app is listed, as Dawsha' { ((Get-Names) -join ',') -eq 'Dawsha' }
Confirm-That 'there is one shortcut, Dawsha' { ((Get-Shortcuts) -join ',') -eq 'Dawsha' }

Start-Process "$two\Uninstall.exe" -ArgumentList '/S' -Wait
Confirm-That 'Dawsha 2 is gone' { -not (Test-Path "$two\dawsha-native.exe") }
Confirm-That 'no shortcut is left' { @(Get-Shortcuts).Count -eq 0 }
Confirm-That 'the data is still kept' { @($data | Where-Object { Test-Path $_ }).Count -eq 2 }
