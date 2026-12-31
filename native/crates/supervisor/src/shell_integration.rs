//! Shell markers emitted by recognized interactive shells so the window gets exact command facts.

pub use crate::script_folder::ScriptFolder;
use std::path::PathBuf;

/// The longest base64 command or folder a script reports, so a whole marker stays within the parser's
/// limit and never reaches a recording with its secret.
const MARKER_PART_MAX: &str = "5464";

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
    if args.iter().any(|arg| runs_a_command(arg)) {
        return Ok(None);
    }
    if name.eq_ignore_ascii_case("bash") {
        return bash_launch(args, secret).map(Some);
    }
    if name.eq_ignore_ascii_case("zsh") {
        return zsh_launch(args, secret);
    }
    Ok(None)
}

fn runs_a_command(arg: &str) -> bool {
    matches!(
        arg.to_ascii_lowercase().as_str(),
        "-c" | "-command" | "-encodedcommand"
    ) || (cfg!(target_os = "macos") && arg == "-lc")
}

fn script_folder() -> Result<ScriptFolder, String> {
    ScriptFolder::create(&std::env::temp_dir())
        .map_err(|_| "The shell integration folder could not be created.".to_string())
}

fn write_script(folder: &ScriptFolder, name: &str, contents: &str) -> Result<PathBuf, String> {
    folder
        .write(name, contents)
        .map_err(|_| "A shell integration script could not be written.".to_string())
}

fn script_text(template: &str, secret: &str) -> String {
    template
        .replace("__DAWSHA_SECRET__", secret)
        .replace("__DAWSHA_MAX__", MARKER_PART_MAX)
}

fn bash_launch(args: &[String], secret: &str) -> Result<ShellIntegration, String> {
    let folder = script_folder()?;
    let path = write_script(&folder, "bashrc", &script_text(BASH, secret))?;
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

fn zsh_launch(args: &[String], secret: &str) -> Result<Option<ShellIntegration>, String> {
    // Without a known home there are no profile files to hand on to, so the shell starts unchanged.
    let Some(user) = ["ZDOTDIR", "HOME", "USERPROFILE"]
        .iter()
        .find_map(std::env::var_os)
    else {
        return Ok(None);
    };
    let folder = script_folder()?;
    for startup in [".zshenv", ".zprofile", ".zlogin"] {
        let script = format!(
            "ZDOTDIR=$DAWSHA_USER_ZDOTDIR\n[[ -f \"$ZDOTDIR/{startup}\" ]] && source \"$ZDOTDIR/{startup}\"\nDAWSHA_USER_ZDOTDIR=$ZDOTDIR\nZDOTDIR=$DAWSHA_INJECT_ZDOTDIR\n"
        );
        write_script(&folder, startup, &script)?;
    }
    write_script(&folder, ".zshrc", &script_text(ZSH, secret))?;
    let mut launch_args = args.to_vec();
    launch_args.push("-i".into());
    let injected = folder.path().to_string_lossy().into_owned();
    Ok(Some(ShellIntegration {
        args: launch_args,
        env: vec![
            (
                "DAWSHA_USER_ZDOTDIR".into(),
                user.to_string_lossy().into_owned(),
            ),
            ("DAWSHA_INJECT_ZDOTDIR".into(), injected.clone()),
            ("ZDOTDIR".into(), injected),
        ],
        folder: Some(folder),
    }))
}

/// Adds Dawsha 1's PowerShell-style prompt markers to an interactive PowerShell command line.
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
    if ($command64.Length -le __DAWSHA_MAX__ -and $folder64.Length -le __DAWSHA_MAX__) {
      [Console]::Write("$esc]133;D;$code;$duration;$command64;$folder64;$global:__DawshaSecret$bel")
    }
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
    let script = script_text(script, secret);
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
__dawsha_ran=0
__dawsha_start=0
__dawsha_seconds=0
__dawsha_folder=''
__dawsha_history=''
__dawsha_report() {
  [[ $2 =~ ^[[:space:]]*[0-9]+\*?[[:space:]]+(.*)$ ]] || return
  local command=${BASH_REMATCH[1]} folder=$__dawsha_folder command64 folder64
  local duration=$(( (SECONDS - __dawsha_seconds) * 1000 ))
  local now=${EPOCHREALTIME//[!0-9]/}
  if [[ -n $now ]]; then duration=$(( (10#$now - __dawsha_start) / 1000 )); fi
  if [[ $OSTYPE == msys* ]]; then folder=${folder//\//\\}; fi
  command64=$(printf '%s' "$command" | base64 | tr -d '\n')
  folder64=$(printf '%s' "$folder" | base64 | tr -d '\n')
  (( ${#command64} <= __DAWSHA_MAX__ && ${#folder64} <= __DAWSHA_MAX__ )) || return
  printf '\033]133;D;%s;%s;%s;%s;%s\007' "$1" "$duration" "$command64" "$folder64" "$__dawsha_secret"
}
__dawsha_prompt() {
  local code=$?
  local entry=$(HISTTIMEFORMAT= builtin history 1)
  if (( __dawsha_ran )) && [[ -o history ]] && [[ $entry != "$__dawsha_history" || ( -z $HISTIGNORE && ! $HISTCONTROL =~ ignorespace|ignoreboth ) ]]; then
    __dawsha_report "$code" "$entry"
  fi
  __dawsha_ran=0
  __dawsha_history=$entry
  local here=$PWD uri
  if [[ $OSTYPE == msys* ]]; then here=$(builtin pwd -W); uri=/$here; else uri=$here; fi
  __dawsha_folder=$here
  uri=${uri//%/%25}; uri=${uri//#/%23}; uri=${uri//\?/%3F}
  printf '\033]7;file://localhost%s\007\033]133;A\007' "$uri"
}
PROMPT_COMMAND=(__dawsha_prompt "${PROMPT_COMMAND[@]}")
PS1="$PS1"'\[\e]133;B\a\]'
PS0='${PS0:$((__dawsha_ran=1,__dawsha_seconds=SECONDS,__dawsha_start=10#0${EPOCHREALTIME//[!0-9]/},0)):0}'$'\e]133;C\a'"$PS0"
"#;

const ZSH: &str = r#"
ZDOTDIR=$DAWSHA_USER_ZDOTDIR
# The /etc/zshrc of macOS put the history in the injected folder, which goes away with the session.
[[ $OSTYPE == darwin* && $HISTFILE == $DAWSHA_INJECT_ZDOTDIR/* ]] && HISTFILE=$ZDOTDIR/.zsh_history
[[ -f $ZDOTDIR/.zshrc ]] && source "$ZDOTDIR/.zshrc"
autoload -Uz add-zsh-hook
zmodload zsh/datetime
__dawsha_secret='__DAWSHA_SECRET__'
__dawsha_command=''
__dawsha_folder=''
__dawsha_started=0
__dawsha_preexec() {
  __dawsha_command=$1
  __dawsha_folder=$PWD
  __dawsha_started=$EPOCHREALTIME
  printf '\033]133;C\007'
}
__dawsha_precmd() {
  local code=$?
  if [[ -n $__dawsha_command ]]; then
    local -i duration=$(( (EPOCHREALTIME - __dawsha_started) * 1000 ))
    local command64 folder64
    command64=$(printf '%s' "$__dawsha_command" | base64 | tr -d '\n')
    folder64=$(printf '%s' "$__dawsha_folder" | base64 | tr -d '\n')
    if (( $#command64 <= __DAWSHA_MAX__ && $#folder64 <= __DAWSHA_MAX__ )); then
      printf '\033]133;D;%s;%s;%s;%s;%s\007' "$code" "$duration" "$command64" "$folder64" "$__dawsha_secret"
    fi
    __dawsha_command=''
  fi
  local uri=$PWD
  uri=${uri//\%/%25}; uri=${uri//\#/%23}; uri=${uri//\?/%3F}
  printf '\033]7;file://localhost%s\007\033]133;A\007' "$uri"
}
add-zsh-hook preexec __dawsha_preexec
add-zsh-hook precmd __dawsha_precmd
PROMPT="$PROMPT"$'%{\e]133;B\a%}'
"#;
