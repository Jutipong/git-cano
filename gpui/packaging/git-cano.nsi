; Git Cano (GPUI shell) — per-user NSIS installer.
; Built by gpui/scripts/build-win.ps1, which passes:
;   /DAPP_VERSION=<x.y.z>  /DAPP_VERSION4=<x.y.z.0>
;   /DSTAGE_DIR=<dir holding git-cano.exe>  /DOUT_FILE=<output .exe>
;   /DICON=<cano.ico path>
; Silent installs (/S) come from the in-app updater after signature checks.

Unicode True
SetCompressor /SOLID lzma

!ifndef APP_VERSION
  !error "APP_VERSION not defined (pass /DAPP_VERSION=x.y.z)"
!endif
!ifndef APP_VERSION4
  !define APP_VERSION4 "${APP_VERSION}.0"
!endif
!ifndef STAGE_DIR
  !error "STAGE_DIR not defined"
!endif
!ifndef OUTFILE_PATH
  !error "OUTFILE_PATH not defined"
!endif
!ifndef ICON_PATH
  !define ICON_PATH "..\..\build\icons\cano.ico"
!endif

!define APP_NAME "Git Cano"
!define APP_EXE "git-cano.exe"
!define APP_PUBLISHER "Jutipong"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\GitCano"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "${OUTFILE_PATH}"
InstallDir "$LOCALAPPDATA\Programs\${APP_NAME}"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel user

VIProductVersion "${APP_VERSION4}"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey "FileDescription" "${APP_NAME} installer"

!include "MUI2.nsh"
!define MUI_ICON "${ICON_PATH}"
!define MUI_UNICON "${ICON_PATH}"
!define MUI_ABORTWARNING

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Install" SecMain
  ; The in-app updater spawns us and quits ~0.8s later; give a running copy a
  ; moment to exit so its executable is no longer locked.
  Sleep 2000

  SetOutPath "$INSTDIR"
  File "${STAGE_DIR}\${APP_EXE}"

  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "${ICON_PATH}"
  CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "${ICON_PATH}"

  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\uninstall.exe"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"
  Delete "$DESKTOP\${APP_NAME}.lnk"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
