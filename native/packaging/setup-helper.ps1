# Used by the installer and the uninstaller. It only ever touches what runs from, or names, the folder given.
param(
  [Parameter(Mandatory = $true)][ValidateSet('Sessions', 'Window', 'Stop', 'Swap', 'Repair', 'Unregister', 'Unname')][string]$Mode,
  [Parameter(Mandatory = $true)][string]$Dir,
  [string]$Shortcut
)
$ErrorActionPreference = 'Stop'
$Dir = $Dir.TrimEnd('\')

function Get-Ours {
  Get-CimInstance Win32_Process | Where-Object {
    $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$Dir\", [StringComparison]::OrdinalIgnoreCase)
  }
}

try {
  if ($Mode -eq 'Sessions') {
    # Each running session is a program the supervisor started; console hosts are not sessions.
    $count = 0
    $all = @(Get-CimInstance Win32_Process)
    foreach ($supervisor in @(Get-Ours | Where-Object { $_.Name -ieq 'dawsha-supervisor.exe' })) {
      $count += @($all | Where-Object {
          $_.ParentProcessId -eq $supervisor.ProcessId -and $_.CreationDate -ge $supervisor.CreationDate -and
          @('conhost.exe', 'OpenConsole.exe') -notcontains $_.Name
        }).Count
    }
    [Console]::Out.Write($count)
  } elseif ($Mode -eq 'Window') {
    [Console]::Out.Write(@(Get-Ours | Where-Object { $_.Name -ieq 'dawsha-native.exe' }).Count)
  } elseif ($Mode -eq 'Stop') {
    # The window is left alone: it may hold unsaved work, so the installer asks for it to be closed.
    $running = @(Get-Ours | Where-Object { $_.Name -ine 'dawsha-native.exe' -and $_.Name -ine 'Uninstall.exe' })
    foreach ($process in $running) { Stop-Process -Id $process.ProcessId -Force -ErrorAction SilentlyContinue }
    foreach ($process in $running) { Wait-Process -Id $process.ProcessId -Timeout 10 -ErrorAction SilentlyContinue }
  } elseif ($Mode -eq 'Swap' -or $Mode -eq 'Repair') {
    # The new files wait in update-new. Each old one is set aside first, and all come back if one step fails.
    $staging = "$Dir\update-new"
    $done = @()
    # bin goes file by file: a folder of that name may hold a person's own files.
    $names = @(Get-ChildItem -LiteralPath $staging -Force | Where-Object { $_.Name -ne 'bin' } | ForEach-Object { $_.Name })
    $names += @(Get-ChildItem -LiteralPath "$staging\bin" -Force | ForEach-Object { "bin\$($_.Name)" })
    if ($Mode -eq 'Swap' -and -not (Test-Path -LiteralPath "$Dir\dawsha-native.exe")) {
      # A first installation replaces nothing: what already has one of these names is not ours.
      foreach ($name in $names) {
        if (Test-Path -LiteralPath "$Dir\$name") { throw "$Dir\$name already exists." }
      }
    }
    New-Item -ItemType Directory -Force "$Dir\bin" | Out-Null
    try {
      foreach ($name in $names) {
        $target = "$Dir\$name"
        $aside = "$target.old"
        $step = [pscustomobject]@{ New = "$staging\$name"; Target = $target; Aside = $aside; Kept = $false; Placed = $false }
        $done += $step
        if (Test-Path -LiteralPath $aside) { Remove-Item -LiteralPath $aside -Recurse -Force }
        if (Test-Path -LiteralPath $target) {
          Rename-Item -LiteralPath $target -NewName "$(Split-Path $name -Leaf).old"
          $step.Kept = $true
        }
        Move-Item -LiteralPath $step.New -Destination $target
        $step.Placed = $true
      }
    } catch {
      [array]::Reverse($done)
      foreach ($step in $done) {
        if ($step.Placed) { Move-Item -LiteralPath $step.Target -Destination $step.New }
        if ($step.Kept) { Move-Item -LiteralPath $step.Aside -Destination $step.Target }
      }
      throw
    }
    foreach ($step in $done) { Remove-Item -LiteralPath $step.Aside -Recurse -Force -ErrorAction SilentlyContinue }
    Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue
  } elseif ($Mode -eq 'Unname') {
    # Only a shortcut that opens a program in this folder is ours.
    if (Test-Path -LiteralPath $Shortcut) {
      $target = (New-Object -ComObject WScript.Shell).CreateShortcut($Shortcut).TargetPath
      if ($target.StartsWith("$Dir\", [StringComparison]::OrdinalIgnoreCase)) { Remove-Item -LiteralPath $Shortcut -Force }
    }
  } else {
    # Takes back the PATH entry and the sign-in entry, only where they still name this folder.
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
    if ($key) {
      $current = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
      $kept = @($current -split ';' | Where-Object { $_.TrimEnd('\') -ine "$Dir\bin" }) -join ';'
      if ($kept -cne $current) { $key.SetValue('Path', $kept, [Microsoft.Win32.RegistryValueKind]::ExpandString) }
      $key.Close()
    }
    $name = 'io.github.mfathy234.dawsha.native'
    $run = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Run', $true)
    if ($run) {
      $command = [string]$run.GetValue($name, '')
      if ($command.TrimStart('"').StartsWith("$Dir\", [StringComparison]::OrdinalIgnoreCase)) { $run.DeleteValue($name) }
      $run.Close()
    }
  }
  exit 0
} catch {
  [Console]::Error.Write($_.Exception.Message)
  exit 1
}
