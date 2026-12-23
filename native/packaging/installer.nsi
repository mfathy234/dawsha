; Dawsha Native (preview) per-user installer. Built by build.ps1; installs beside Electron Dawsha
; without touching its files or profile. Data lives in %LOCALAPPDATA%\DawshaNative.
Unicode true
!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef OUTDIR
  !define OUTDIR "..\target\dist"
!endif
!define APP "Dawsha Native (preview)"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\DawshaNativePreview"

!include "FileFunc.nsh"

Name "${APP}"
OutFile "${OUTDIR}\Dawsha-Native-Preview-Setup-${VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\DawshaNative"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ShowInstDetails nevershow

Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section "Install"
  ; Stop a running supervisor so its exe can be replaced.
  nsExec::Exec 'taskkill /F /IM dawsha-supervisor.exe'
  SetOutPath "$INSTDIR"
  File "..\target\release\dawsha-native.exe"
  File "..\target\release\dawsha-supervisor.exe"
  File "..\target\release\dawsha.exe"
  SetOutPath "$INSTDIR\request-feed"
  File /r "..\target\release\request-feed\*.*"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortCut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\dawsha-native.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "Dawsha"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\dawsha-native.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  ; A silent install is an in-app update: open the window again afterwards, unless it was
  ; installed while quitting (/NORUN).
  IfSilent 0 done
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/NORUN" $1
  IfErrors 0 done
  Exec '"$INSTDIR\dawsha-native.exe"'
  done:
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /F /IM dawsha-supervisor.exe'
  nsExec::Exec 'taskkill /F /IM dawsha-native.exe'
  Delete "$INSTDIR\dawsha-native.exe"
  Delete "$INSTDIR\dawsha-supervisor.exe"
  Delete "$INSTDIR\dawsha.exe"
  !include "${OUTDIR}\uninstall-feed.nsh"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${UNINST_KEY}"
SectionEnd
