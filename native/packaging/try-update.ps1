# Tries the whole move from Dawsha 1 to Dawsha 2 with the real programs: install 1.16.6, update it the way its own
# updater does, see that the first window takes Dawsha 1 away and keeps its shortcut, update again, remove Dawsha 2. Only for a throw-away GitHub machine, because it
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
  for ($i = 0; $i -lt 180; $i++) {
    if (& $Check) { "ok: $What"; return }
    Start-Sleep -Milliseconds 500
  }
  throw "failed: $What"
}
# The window this opens stays open, and Start-Process -Wait would wait for it too.
function Update-FromOne {
  $setup = Start-Process $New -ArgumentList '--updated', '/S' -PassThru
  if (-not $setup.WaitForExit(120000)) { throw 'failed: the installer did not end' }
}
# Only the copy this script installed.
function Close-Two { Get-Process dawsha-native, dawsha-supervisor -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$two\*" } | Stop-Process -Force; Start-Sleep 2 }
function Get-Names { @(Get-ItemProperty "$uninstall\*" -ErrorAction SilentlyContinue | Where-Object DisplayName -like 'Dawsha*' | ForEach-Object DisplayName) }
function Get-Shortcuts { @(Get-ChildItem $menu -Recurse -Filter 'Dawsha*.lnk' | ForEach-Object BaseName | Sort-Object) }

Start-Process $Old -ArgumentList '/S' -Wait
Confirm-That 'Dawsha 1 is installed' { Test-Path "$one\Dawsha.exe" }
$desktop = "$([Environment]::GetFolderPath('Desktop'))\Dawsha.lnk"
function Get-Target([string]$Link) { if (Test-Path $Link) { (New-Object -ComObject WScript.Shell).CreateShortcut($Link).TargetPath } }
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
Set-ItemProperty $run 'dawsha-1-try' "`"$one\Dawsha.exe`" --hidden"
Confirm-That 'Dawsha 1 is on the desktop' { (Get-Target $desktop) -eq "$one\Dawsha.exe" }
foreach ($file in $data) {
  New-Item -ItemType Directory -Force (Split-Path $file) | Out-Null
  Set-Content $file 'kept'
}

Update-FromOne
Confirm-That 'Dawsha 2 is installed' { (Test-Path "$two\dawsha-native.exe") -and (Test-Path "$two\dawsha-supervisor.exe") }
# The window takes the marker away once it has read it.
Confirm-That 'the first window opens to list what can be brought over' { (Get-Process dawsha-native -ErrorAction SilentlyContinue) -or -not (Test-Path "$two\from-dawsha-1") }
# Dawsha 1's uninstaller ends every program whose path begins with its folder's text.
Confirm-That 'Dawsha 1 cannot end Dawsha 2' { -not $two.StartsWith($one, [StringComparison]::OrdinalIgnoreCase) }
Confirm-That 'the first window removes Dawsha 1' { -not (Test-Path "$one\Dawsha.exe") }
Confirm-That 'the desktop shortcut opens Dawsha 2' { (Get-Target $desktop) -eq "$two\dawsha-native.exe" }
Confirm-That 'Dawsha 1 no longer starts with Windows' { -not (Get-ItemProperty $run).'dawsha-1-try' }
Confirm-That 'Dawsha 1 left no link handler' { -not (Test-Path 'HKCU:\Software\Classes\dawsha-action') }
Confirm-That 'one app is listed after the switch' { ((Get-Names) -join ',') -eq 'Dawsha' }
Confirm-That 'the Start menu has one Dawsha' { ((Get-Shortcuts) -join ',') -eq 'Dawsha' }

# Only a real installation brings this file back.
$small = "$two\bin\dawsha-native.cmd"
Remove-Item $small
Update-FromOne
Confirm-That 'Dawsha 1 updating once more only opens Dawsha 2' { -not (Test-Path $small) }
Close-Two

# The window asks before it does this: an open Dawsha 1 is closed by its own uninstaller.
Start-Process $Old -ArgumentList '/S' -Wait
Start-Process "$one\Dawsha.exe"
Confirm-That 'Dawsha 1 is open' { Get-Process Dawsha -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq "$one\Dawsha.exe" } }
Start-Process "$one\Uninstall Dawsha.exe" -ArgumentList '/currentuser', '/S'
Confirm-That 'an open Dawsha 1 is closed and removed' { -not (Test-Path "$one\Dawsha.exe") }
Confirm-That 'Dawsha 2 is untouched' { (Test-Path "$two\dawsha-native.exe") -and (Test-Path "$two\Uninstall.exe") }
Confirm-That 'both data folders are kept' { @($data | Where-Object { Test-Path $_ }).Count -eq 2 }

Start-Process $New -ArgumentList '/S', '/FROMAPP', '/NORUN' -Wait
Confirm-That 'an update replaced the program' { Test-Path $small }
Confirm-That 'one app is listed, as Dawsha' { ((Get-Names) -join ',') -eq 'Dawsha' }
Confirm-That 'there is one shortcut, Dawsha' { ((Get-Shortcuts) -join ',') -eq 'Dawsha' }

Remove-Item "$two\dawsha-native.exe"
Start-Process $New -ArgumentList '/S', '/NORUN' -Wait
Confirm-That 'a lost program is put back' { Test-Path "$two\dawsha-native.exe" }

Start-Process "$two\Uninstall.exe" -ArgumentList '/S' -Wait
Confirm-That 'Dawsha 2 is gone' { -not (Test-Path "$two\dawsha-native.exe") }
Confirm-That 'no shortcut is left' { @(Get-Shortcuts).Count -eq 0 }
Confirm-That 'the data is still kept' { @($data | Where-Object { Test-Path $_ }).Count -eq 2 }
