//! Shell markers emitted by recognized interactive shells so the window gets exact command facts.

/// Adds Electron's PowerShell-style prompt markers to an interactive PowerShell command line.
/// Returns None for other shells and for explicitly non-interactive commands.
pub fn integrated_args(program: &str, args: &[String]) -> Option<Vec<String>> {
    let name = program
        .rsplit(['/', '\\'])
        .next()?
        .strip_suffix(".exe")
        .unwrap_or_else(|| program.rsplit(['/', '\\']).next().unwrap_or(program));
    if !name.eq_ignore_ascii_case("pwsh") && !name.eq_ignore_ascii_case("powershell") {
        return None;
    }
    if args.iter().any(|arg| {
        matches!(
            arg.to_ascii_lowercase().as_str(),
            "-c" | "-command" | "-encodedcommand"
        )
    }) {
        return None;
    }
    let script = r#"
$global:__DawshaPrompt = $function:prompt
$global:__DawshaReadLine = $function:PSConsoleHostReadLine
$global:__DawshaCommand = $null
$global:__DawshaStarted = $null
function global:PSConsoleHostReadLine {
  if ($global:__DawshaReadLine) { $line = & $global:__DawshaReadLine }
  else { $line = [Microsoft.PowerShell.PSConsoleReadLine]::ReadLine($host.Runspace, $ExecutionContext) }
  if ([string]::IsNullOrWhiteSpace($line)) { return $line }
  $global:__DawshaCommand = $line
  $global:__DawshaStarted = [Diagnostics.Stopwatch]::StartNew()
  [Console]::Write(([char]27) + ']133;C' + [char]7)
  return $line
}
function global:prompt {
  $ok = $?
  $code = if ($ok) { 0 } elseif ($LASTEXITCODE) { $LASTEXITCODE } else { 1 }
  $esc = [char]27
  $bel = [char]7
  if ($global:__DawshaCommand) {
    $duration = if ($global:__DawshaStarted) { [Math]::Max(0, [int64]$global:__DawshaStarted.ElapsedMilliseconds) } else { 0 }
    $command64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($global:__DawshaCommand))
    $folder64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($PWD.ProviderPath))
    [Console]::Write("$esc]133;D;$code;$duration;$command64;$folder64$bel")
    $global:__DawshaCommand = $null
    $global:__DawshaStarted = $null
  }
  if ($PWD.Provider.Name -eq 'FileSystem') {
    $uri = [uri]::new($PWD.ProviderPath + [IO.Path]::DirectorySeparatorChar)
    [Console]::Write("$esc]7;$($uri.AbsoluteUri)$bel")
  }
  [Console]::Write("$esc]133;A$bel")
  if ($global:__DawshaPrompt) { $text = & $global:__DawshaPrompt } else { $text = "PS $PWD> " }
  return "$text$esc]133;B$bel"
}
"#;
    let mut result = args.to_vec();
    result.extend([
        "-NoLogo".into(),
        "-NoExit".into(),
        "-EncodedCommand".into(),
        encode_utf16(script),
    ]);
    Some(result)
}

fn encode_utf16(text: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::new();
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk.first().copied().unwrap_or(0);
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        let values = [
            first >> 2,
            ((first & 3) << 4) | (second >> 4),
            ((second & 15) << 2) | (third >> 6),
            third & 63,
        ];
        for (index, value) in values.iter().enumerate() {
            if index > chunk.len() {
                out.push('=');
            } else if let Some(byte) = TABLE.get(usize::from(*value)) {
                out.push(char::from(*byte));
            }
        }
    }
    out
}
