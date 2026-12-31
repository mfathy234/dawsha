; Dawsha 2 per-user installer. Built by build.ps1; installs beside Dawsha 1
; without touching its files or profile. Data lives in %LOCALAPPDATA%\DawshaNative.
; New files are unpacked into update-new and swapped in by setup-helper.ps1, so a failed update leaves
; the installed version as it was. Only processes that run from the install folder are ever stopped.
; Switches: /S silent, /FROMAPP the app already asked about running sessions, /NORUN do not reopen.
; Dawsha 1 updates itself by running this file with "--updated /S", plus "--force-run" when the person pressed
; Restart. The window opens either way, or the person would keep opening Dawsha 1 without seeing the new one.
; Once Dawsha 2 is there, such a run only opens it: it updates itself.
Unicode true
!ifndef VERSION
  !error "Pass /DVERSION (build.ps1 reads it from Cargo.toml)."
!endif
!ifndef TARGET
  !define TARGET "..\target"
!endif
!ifndef OUTDIR
  !define OUTDIR "${TARGET}\dist"
!endif
; The Start menu and the list of installed apps say 2 while Dawsha 1 is installed beside it, and
; "Dawsha" once it is gone. The window does the same after it removes Dawsha 1 (old_app.rs).
!define APP "Dawsha"
!define APP_BESIDE "Dawsha 2"
!define OLD_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\c6cd1757-5d34-516a-8aec-6259feb82845"
!define OLD_APP_KEY "Software\c6cd1757-5d34-516a-8aec-6259feb82845"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dawsha2"
!define POWERSHELL '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\setup-helper.ps1"'

!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "WinMessages.nsh"

Name "Dawsha"
OutFile "${OUTDIR}\Dawsha-Setup-${VERSION}.exe"
; Not a name beginning with "Dawsha": Dawsha 1's uninstaller ends every program whose path begins with
; its own folder's, ...\Programs\Dawsha.
InstallDir "$LOCALAPPDATA\Programs\NativeDawsha"
; An update goes where the person installed it.
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ShowInstDetails nevershow
Icon "..\crates\desktop\assets\icon.ico"
UninstallIcon "..\crates\desktop\assets\icon.ico"

Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Var FromApp
Var Reopen
Var FirstFromOld
Var Tell
Var Repair
Var ShownName

; Leaves the helper's exit code in $0 and what it printed in $1.
!macro Helper MODE
  nsExec::ExecToStack '${POWERSHELL} -Mode ${MODE} -Dir "$INSTDIR"'
  Pop $0
  Pop $1
!macroend

; Leaves in $ShownName what the Start menu and the list of installed apps call this app.
!macro NameFunction UN
Function ${UN}ChooseName
  ReadRegStr $R2 HKCU "${OLD_KEY}" "DisplayName"
  ${If} $R2 == ""
    SetRegView 64
    ReadRegStr $R2 HKLM "${OLD_KEY}" "DisplayName"
    SetRegView lastused
  ${EndIf}
  ${If} $R2 == ""
    StrCpy $ShownName "${APP}"
  ${Else}
    StrCpy $ShownName "${APP_BESIDE}"
  ${EndIf}
FunctionEnd
!macroend
!insertmacro NameFunction ""
!insertmacro NameFunction "un."

; Removes the "Dawsha" shortcut only when it opens this installation; Dawsha 1 has one of the same name.
!macro Unname
  nsExec::ExecToStack '${POWERSHELL} -Mode Unname -Dir "$INSTDIR" -Shortcut "$SMPROGRAMS\${APP}.lnk"'
  Pop $0
  Pop $1
!macroend

; The installed version stays as it was.
Function GiveUp
  SetOutPath "$PLUGINSDIR"
  RMDir /r "$INSTDIR\update-new"
  RMDir "$INSTDIR"
  SetErrorLevel 2
  ${If} $Tell == 1
    MessageBox MB_OK|MB_ICONEXCLAMATION "Dawsha 2 could not be installed. Dawsha 1 is unchanged: open it from the Start menu."
  ${EndIf}
  ${If} $FromApp == 1
    MessageBox MB_OK|MB_ICONEXCLAMATION "Dawsha could not be updated. The installed version is unchanged."
    ${If} $Reopen == 1
    ${AndIf} ${FileExists} "$INSTDIR\dawsha-native.exe"
      Exec '"$INSTDIR\dawsha-native.exe"'
    ${EndIf}
  ${EndIf}
  Abort
FunctionEnd

Section "Install"
  InitPluginsDir
  File "/oname=$PLUGINSDIR\setup-helper.ps1" "setup-helper.ps1"
  ${GetParameters} $R0
  StrCpy $FromApp 0
  ClearErrors
  ${GetOptions} $R0 "/FROMAPP" $R1
  ${IfNot} ${Errors}
    StrCpy $FromApp 1
  ${EndIf}
  StrCpy $Reopen 0
  ClearErrors
  ${GetOptions} $R0 "/NORUN" $R1
  ${If} ${Errors}
    StrCpy $Reopen 1
  ${EndIf}
  StrCpy $FirstFromOld 0
  StrCpy $Tell 0
  ClearErrors
  ${GetOptions} $R0 "--updated" $R1
  ${IfNot} ${Errors}
    ${If} ${FileExists} "$INSTDIR\dawsha-native.exe"
      SetOutPath "$INSTDIR"
      Exec '"$INSTDIR\dawsha-native.exe"'
      SetErrorLevel 0
      Quit
    ${EndIf}
    StrCpy $FirstFromOld 1
    ClearErrors
    ${GetOptions} $R0 "--force-run" $R1
    ${IfNot} ${Errors}
      ; The person pressed Restart and is waiting for a window.
      StrCpy $Tell 1
    ${EndIf}
  ${EndIf}

  ${If} ${FileExists} "$INSTDIR\portable.txt"
    MessageBox MB_OK|MB_ICONEXCLAMATION "This folder holds a portable copy of Dawsha. Choose another folder." /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}

  ; An installation of ours that lost its program (a virus scanner took it) is put right.
  StrCpy $Repair 0
  ReadRegStr $R2 HKCU "${UNINST_KEY}" "InstallLocation"
  ${If} $R2 == $INSTDIR
  ${AndIf} ${FileExists} "$INSTDIR\Uninstall.exe"
    StrCpy $Repair 1
  ${EndIf}

  ; A first installation never replaces anything: a file or folder of ours that is already there is someone else's.
  ${IfNot} ${FileExists} "$INSTDIR\dawsha-native.exe"
  ${AndIf} $Repair == 0
    ; Removing Dawsha 1 ends or deletes everything whose path begins with its folder's.
    ReadRegStr $R2 HKCU "${OLD_APP_KEY}" "InstallLocation"
    ${If} $R2 == ""
      StrCpy $R2 "$LOCALAPPDATA\Programs\Dawsha"
    ${EndIf}
    StrLen $R3 $R2
    StrCpy $R4 $INSTDIR $R3
    ${If} $R4 == $R2
      MessageBox MB_OK|MB_ICONEXCLAMATION "Removing Dawsha 1 later would also remove what is in this folder. Choose a folder whose path does not begin with $R2." /SD IDOK
      SetErrorLevel 2
      Abort
    ${EndIf}
    ${If} ${FileExists} "$INSTDIR\dawsha-supervisor.exe"
    ${OrIf} ${FileExists} "$INSTDIR\dawsha.exe"
    ${OrIf} ${FileExists} "$INSTDIR\Uninstall.exe"
    ${OrIf} ${FileExists} "$INSTDIR\request-feed\*.*"
    ${OrIf} ${FileExists} "$INSTDIR\bin\dawsha-native.cmd"
      MessageBox MB_OK|MB_ICONEXCLAMATION "This folder already holds files with the same names as Dawsha. Choose another folder." /SD IDOK
      SetErrorLevel 2
      Abort
    ${EndIf}
  ${EndIf}

  ; Running sessions end with the update. The app asked already; anyone else is asked here.
  !insertmacro Helper Sessions
  ${If} $0 != 0
    Call GiveUp
  ${EndIf}
  IntOp $2 $1 + 0
  ${If} $2 > 0
  ${AndIf} $FromApp != 1
    MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "Running sessions that will end with this update: $2. Save the work in them first." /SD IDCANCEL IDOK sessions_accepted
    Call GiveUp
    sessions_accepted:
  ${EndIf}

  ; The window is never stopped from here. One that is quitting to update gets half a minute.
  StrCpy $3 0
  window_check:
  !insertmacro Helper Window
  ${If} $0 != 0
    Call GiveUp
  ${EndIf}
  ${If} $1 != "0"
    ${If} $FromApp == 1
    ${AndIf} $3 < 60
      IntOp $3 $3 + 1
      Sleep 500
      Goto window_check
    ${EndIf}
    ${IfNot} ${Silent}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Dawsha is open. Close it, then press Retry." IDRETRY window_check
    ${EndIf}
    ; It is still open, so there is nothing to reopen.
    StrCpy $Reopen 0
    Call GiveUp
  ${EndIf}

  RMDir /r "$INSTDIR\update-new"
  ClearErrors
  SetOutPath "$INSTDIR\update-new"
  File "${TARGET}\release\dawsha-native.exe"
  File "${TARGET}\release\dawsha-supervisor.exe"
  File "${TARGET}\release\dawsha.exe"
  File "..\..\LICENSE"
  File "..\..\THIRD_PARTY_NOTICES.md"
  SetOutPath "$INSTDIR\update-new\request-feed"
  File /r "${TARGET}\release\request-feed\*.*"
  SetOutPath "$INSTDIR\update-new\bin"
  File "dawsha-native.cmd"
  WriteUninstaller "$INSTDIR\update-new\Uninstall.exe"
  ${If} ${Errors}
    Call GiveUp
  ${EndIf}
  SetOutPath "$PLUGINSDIR"

  !insertmacro Helper Stop
  ${If} $0 != 0
    Call GiveUp
  ${EndIf}
  ${If} $Repair == 1
    !insertmacro Helper Repair
  ${Else}
    !insertmacro Helper Swap
  ${EndIf}
  ${If} $0 != 0
    Call GiveUp
  ${EndIf}

  SetOutPath "$INSTDIR"
  Call ChooseName
  ${If} $ShownName == "${APP}"
    Delete "$SMPROGRAMS\${APP_BESIDE}.lnk"
  ${Else}
    !insertmacro Unname
  ${EndIf}
  CreateShortCut "$SMPROGRAMS\$ShownName.lnk" "$INSTDIR\dawsha-native.exe"
  ; The first window after Dawsha 1's update lists what can be brought over, also when it opens later.
  ${If} $FirstFromOld == 1
    FileOpen $2 "$INSTDIR\from-dawsha-1" w
    FileClose $2
  ${EndIf}
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "$ShownName"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "Dawsha"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\dawsha-native.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  ; A silent install is an in-app update: open the window again afterwards, unless it was
  ; installed while quitting (/NORUN).
  ${If} ${Silent}
  ${AndIf} $Reopen == 1
    Exec '"$INSTDIR\dawsha-native.exe"'
  ${EndIf}
SectionEnd

Section "Uninstall"
  InitPluginsDir
  File "/oname=$PLUGINSDIR\setup-helper.ps1" "setup-helper.ps1"

  !insertmacro Helper Sessions
  IntOp $2 $1 + 0
  ${If} $0 == 0
  ${AndIf} $2 > 0
    MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "Running sessions that will end: $2. Save the work in them first." /SD IDOK IDOK un_sessions_accepted
    Abort
    un_sessions_accepted:
  ${EndIf}

  un_window_check:
  !insertmacro Helper Window
  ${If} $0 == 0
  ${AndIf} $1 != "0"
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Dawsha is open. Close it, then press Retry." /SD IDCANCEL IDRETRY un_window_check
    Abort
  ${EndIf}

  !insertmacro Helper Stop
  !insertmacro Helper Unregister
  SendMessage ${HWND_BROADCAST} ${WM_WININICHANGE} 0 "STR:Environment" /TIMEOUT=5000

  Delete "$INSTDIR\dawsha-native.exe"
  Delete "$INSTDIR\dawsha-supervisor.exe"
  Delete "$INSTDIR\dawsha.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\bin\dawsha-native.cmd"
  RMDir "$INSTDIR\bin"
  !include "${OUTDIR}\uninstall-feed.nsh"
  Delete "$INSTDIR\from-dawsha-1"
  Delete "$INSTDIR\Uninstall.exe"
  Delete "$SMPROGRAMS\${APP_BESIDE}.lnk"
  !insertmacro Unname
  ${If} $0 != 0
    Call un.ChooseName
    ${If} $ShownName == "${APP}"
      Delete "$SMPROGRAMS\${APP}.lnk"
    ${EndIf}
  ${EndIf}
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINST_KEY}"
  MessageBox MB_OK|MB_ICONINFORMATION "Your Dawsha data stays in $LOCALAPPDATA\DawshaNative. Delete that folder yourself if you no longer want it." /SD IDOK
SectionEnd
