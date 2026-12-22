//! Shell markers emitted by recognized interactive shells so the window gets exact command facts.

use std::path::{Path, PathBuf};

/// A session-owned folder containing injected shell startup scripts.
pub struct ScriptFolder(PathBuf);

impl ScriptFolder {
    /// The private folder containing the startup scripts.
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Removes the private script folder when its session ends.
    pub fn remove(self) -> std::io::Result<()> {
        match std::fs::remove_dir_all(&self.0) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }
}

impl Drop for ScriptFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Arguments, environment and owned files required by one shell integration.
pub struct ShellIntegration {
    /// Arguments appended or substituted for the shell.
    pub args: Vec<String>,
    /// Environment values required for startup scripts.
    pub env: Vec<(String, String)>,
    /// Temporary startup files, removed when this value is dropped.
    pub folder: Option<ScriptFolder>,
}

/// Configures a recognized shell with per-session, authenticated completion markers.
pub fn integrated_launch(
    program: &str,
    args: &[String],
    secret: &str,
) -> Result<Option<ShellIntegration>, String> {
    let Some(name) = program.rsplit(['/', '\\']).next() else {
        return Ok(None);
    };
    let name = name.strip_suffix(".exe").map_or(name, |plain| plain);
    if name.eq_ignore_ascii_case("pwsh") || name.eq_ignore_ascii_case("powershell") {
        return Ok(
            integrated_args(program, args, secret).map(|args| ShellIntegration {
                args,
                env: Vec::new(),
                folder: None,
            }),
        );
    }
    if name.eq_ignore_ascii_case("bash") {
        return bash_launch(args, secret).map(Some);
    }
    if name.eq_ignore_ascii_case("zsh") {
        return zsh_launch(args, secret).map(Some);
    }
    Ok(None)
}

fn script_folder() -> Result<ScriptFolder, String> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    for _ in 0..8 {
        let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("dawsha-shell-{}-{seq}", std::process::id()));
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok(ScriptFolder(path)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("The shell integration folder could not be created.".into()),
        }
    }
    Err("The shell integration folder could not be created.".into())
}

fn write_script(folder: &ScriptFolder, name: &str, contents: &str) -> Result<PathBuf, String> {
    let path = folder.path().join(name);
    std::fs::write(&path, contents)
        .map_err(|_| "A shell integration script could not be written.".to_string())?;
    Ok(path)
}

fn bash_launch(args: &[String], secret: &str) -> Result<ShellIntegration, String> {
    let folder = script_folder()?;
    let script = BASH.replace("__DAWSHA_SECRET__", secret);
    let path = write_script(&folder, "bashrc", &script)?;
    let login = args.iter().any(|arg| arg == "-l" || arg == "--login");
    let mut launch_args = vec!["--init-file".into(), path.to_string_lossy().into_owned()];
    launch_args.extend(
        args.iter()
            .filter(|arg| *arg != "-l" && *arg != "--login")
            .cloned(),
    );
    launch_args.push("-i".into());
    Ok(ShellIntegration {
        args: launch_args,
        env: vec![(
            "DAWSHA_SHELL_LOGIN".into(),
            if login { "1" } else { "0" }.into(),
        )],
        folder: Some(folder),
    })
}

fn zsh_launch(args: &[String], secret: &str) -> Result<ShellIntegration, String> {
    let folder = script_folder()?;
    let user = std::env::var_os("ZDOTDIR")
        .or_else(|| std::env::var_os("HOME"))
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .map_or_else(std::env::temp_dir, PathBuf::from);
    for startup in [".zshenv", ".zprofile", ".zlogin"] {
        let script = format!(
            "ZDOTDIR=\"$DAWSHA_USER_ZDOTDIR\"\n[[ -f \\\"$ZDOTDIR/{startup}\\\" ]] && source \\\"$ZDOTDIR/{startup}\\\"\nDAWSHA_USER_ZDOTDIR=$ZDOTDIR\nZDOTDIR=$DAWSHA_INJECT_ZDOTDIR\n"
        );
        write_script(&folder, startup, &script)?;
    }
    write_script(&folder, ".zshrc", &ZSH.replace("__DAWSHA_SECRET__", secret))?;
    let mut launch_args = args.to_vec();
    launch_args.push("-i".into());
    Ok(ShellIntegration {
        args: launch_args,
        env: vec![
            (
                "DAWSHA_USER_ZDOTDIR".into(),
                user.to_string_lossy().into_owned(),
            ),
            (
                "DAWSHA_INJECT_ZDOTDIR".into(),
                folder.path().to_string_lossy().into_owned(),
            ),
            (
                "ZDOTDIR".into(),
                folder.path().to_string_lossy().into_owned(),
            ),
        ],
        folder: Some(folder),
    })
}

/// Adds Electron's PowerShell-style prompt markers to an interactive PowerShell command line.
/// Returns None for other shells and for explicitly non-interactive commands.
pub fn integrated_args(program: &str, args: &[String], secret: &str) -> Option<Vec<String>> {
    let name = program.rsplit(['/', '\\']).next()?;
    let name = name.strip_suffix(".exe").map_or(name, |plain| plain);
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
$global:__DawshaStartedFolder = $null
$global:__DawshaSecret = '__DAWSHA_SECRET__'
function global:PSConsoleHostReadLine {
  if ($global:__DawshaReadLine) { $line = & $global:__DawshaReadLine }
  else { $line = [Microsoft.PowerShell.PSConsoleReadLine]::ReadLine($host.Runspace, $ExecutionContext) }
  if ([string]::IsNullOrWhiteSpace($line)) { return $line }
  $global:__DawshaCommand = $line
  $global:__DawshaStarted = [Diagnostics.Stopwatch]::StartNew()
  $global:__DawshaStartedFolder = $PWD.ProviderPath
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
    $folder64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($global:__DawshaStartedFolder))
    [Console]::Write("$esc]133;D;$code;$duration;$command64;$folder64;$global:__DawshaSecret$bel")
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
    let script = script.replace("__DAWSHA_SECRET__", secret);
    let mut result = args.to_vec();
    result.extend([
        "-NoLogo".into(),
        "-NoExit".into(),
        "-EncodedCommand".into(),
        encode_utf16(&script),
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
        let mut input = [0; 3];
        for (index, byte) in chunk.iter().enumerate() {
            if let Some(slot) = input.get_mut(index) {
                *slot = *byte;
            }
        }
        let [first, second, third] = input;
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

const BASH: &str = r#"
if [[ $DAWSHA_SHELL_LOGIN == 1 ]]; then
  [[ -f /etc/profile ]] && source /etc/profile
  for __dawsha_profile in ~/.bash_profile ~/.bash_login ~/.profile; do
    if [[ -f $__dawsha_profile ]]; then source "$__dawsha_profile"; break; fi
  done
else
  [[ -f ~/.bashrc ]] && source ~/.bashrc
fi
__dawsha_secret='__DAWSHA_SECRET__'
__dawsha_folder=$PWD
__dawsha_start=$SECONDS
__dawsha_prompt() {
  local code=$?
  local duration=$(( (SECONDS - __dawsha_start) * 1000 ))
  local command64 folder64 command
  command=$(fc -ln -1)
  command64=$(printf '%s' "$command" | base64 | tr -d '\n')
  folder64=$(printf '%s' "$__dawsha_folder" | base64 | tr -d '\n')
  printf '\033]133;D;%s;%s;%s;%s;%s\007' "$code" "$duration" "$command64" "$folder64" "$__dawsha_secret"
  local uri=$PWD
  uri=${uri//%/%25}; uri=${uri//#/%23}; uri=${uri//\?/%3F}
  printf '\033]7;file://localhost%s\007\033]133;A\007' "$uri"
  __dawsha_folder=$PWD
  __dawsha_start=$SECONDS
}
PROMPT_COMMAND=(__dawsha_prompt "${PROMPT_COMMAND[@]}")
PS1="$PS1"'\[\e]133;B\a\]'
PS0=$'\e]133;C\a'"$PS0"
"#;

const ZSH: &str = r#"
ZDOTDIR=$DAWSHA_USER_ZDOTDIR
[[ -f $ZDOTDIR/.zshrc ]] && source "$ZDOTDIR/.zshrc"
autoload -Uz add-zsh-hook
__dawsha_secret='__DAWSHA_SECRET__'
__dawsha_command=''
__dawsha_folder=''
__dawsha_started=$EPOCHREALTIME
__dawsha_preexec() {
  __dawsha_command=$1
  __dawsha_folder=$PWD
  __dawsha_started=$EPOCHREALTIME
  printf '\033]133;C\007'
}
__dawsha_precmd() {
  local code=$?
  local duration=$(( (EPOCHREALTIME - __dawsha_started) * 1000 ))
  local command64 folder64
  command64=$(printf '%s' "$__dawsha_command" | base64 | tr -d '\n')
  folder64=$(printf '%s' "$__dawsha_folder" | base64 | tr -d '\n')
  printf '\033]133;D;%s;%s;%s;%s;%s\007' "$code" "$duration" "$command64" "$folder64" "$__dawsha_secret"
  local uri=$PWD
  uri=${uri//%/%25}; uri=${uri//#/%23}; uri=${uri//\?/%3F}
  printf '\033]7;file://localhost%s\007\033]133;A\007'
}
add-zsh-hook preexec __dawsha_preexec
add-zsh-hook precmd __dawsha_precmd
PROMPT="$PROMPT"$'%{\e]133;B\a%}'
"#;
