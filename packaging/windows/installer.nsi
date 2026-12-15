; MicMixer setup wizard for Windows (built with NSIS: makensis -DVERSION=x.y.z -DROOT=<repo> installer.nsi)
;
; Installs for the current user only (no admin prompt) into %LOCALAPPDATA%\Programs\MicMixer, so
; MicMixer can update itself later. Adds Start menu / desktop shortcuts, an uninstaller in
; Settings > Apps, optional start-with-Windows, and helps with the VB-CABLE driver.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef ROOT
  !define ROOT "../.."
!endif

; Display name. Internal names (install folder, MicMixer.exe, registry keys, the startup entry)
; stay "MicMixer" so existing installs, settings and auto-updates keep working after the rename.
!define APP "Tab and App Mixer"
!define OLDAPP "MicMixer"
!define EXE "MicMixer.exe"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\MicMixer"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define VBCABLE_URL "https://vb-audio.com/Cable/"

Name "${APP}"
OutFile "${ROOT}/dist/MicMixer-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\MicMixer"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
RequestExecutionLevel user
BrandingText "${APP} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} Setup"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "GPL-3.0"

!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "LogicLib.nsh"
!include "Sections.nsh"

!define MUI_ICON "${ROOT}/packaging/micmixer.ico"
!define MUI_UNICON "${ROOT}/packaging/micmixer.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC

!define MUI_WELCOMEPAGE_TITLE "Welcome to ${APP} ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "This will install ${APP}, a per-app volume mixer with microphone control, per-tab browser control and a virtual mic for calls.$\r$\n$\r$\nNo administrator rights are needed. ${APP} updates itself automatically after this.$\r$\n$\r$\nClick Next to continue."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${ROOT}/packaging/windows/LICENSE.txt"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Start ${APP} now"
!define MUI_FINISHPAGE_TEXT "${APP} is installed. You'll find it in the Start menu.$\r$\n$\r$\nFor per-tab browser control, click $\"Browser tab control$\" at the bottom of ${APP} once it's running."
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; ---------------------------------------------------------------------------------------------


; Close a running MicMixer so its files can be replaced.
!macro CloseMicMixer
  nsExec::Exec 'taskkill /IM ${EXE}'
  Sleep 1500
  nsExec::Exec 'taskkill /F /IM ${EXE}'
  Sleep 300
!macroend

Section "${APP} (required)" SecMain
  SectionIn RO
  !insertmacro CloseMicMixer
  SetOutPath "$INSTDIR"
  File "/oname=${EXE}" "${ROOT}/dist/MicMixer-Windows-x64.exe"
  File "${ROOT}/packaging/micmixer.ico"
  Delete "$INSTDIR\${EXE}.old"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Shortcuts from before the rename.
  Delete "$SMPROGRAMS\${OLDAPP}.lnk"
  Delete "$DESKTOP\${OLDAPP}.lnk"
  CreateShortCut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\micmixer.ico"

  ; Settings > Apps entry.
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\micmixer.ico"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "https://github.com/Zachsquach56/micmixer"
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" 9000
SectionEnd

Section "Desktop shortcut" SecDesktop
  CreateShortCut "$DESKTOP\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\micmixer.ico"
SectionEnd

Section "Start ${APP} when Windows starts" SecAutostart
  WriteRegStr HKCU "${RUN_KEY}" "${OLDAPP}" '"$INSTDIR\${EXE}" --minimized'
SectionEnd

Section "Get VB-CABLE (needed to send apps into calls)" SecVBCable
  MessageBox MB_OK|MB_ICONINFORMATION "To send apps into Discord/Zoom calls, ${APP} uses the free VB-CABLE driver.$\r$\n$\r$\nThe download page will open now. Download the zip, extract it, right-click VBCABLE_Setup_x64.exe and choose $\"Run as administrator$\", click Install Driver, then restart your PC.$\r$\n$\r$\nYou can skip this if you only want the volume mixer."
  ExecShell "open" "${VBCABLE_URL}"
SectionEnd

LangString DESC_Main ${LANG_ENGLISH} "The ${APP} app and Start menu shortcut."
LangString DESC_Desktop ${LANG_ENGLISH} "Put a ${APP} icon on the desktop."
LangString DESC_Autostart ${LANG_ENGLISH} "Start ${APP} minimized when you sign in. You can change this later inside ${APP}."
LangString DESC_VBCable ${LANG_ENGLISH} "Open the VB-CABLE download page with install steps. Only needed for the virtual mic."
!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} $(DESC_Main)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} $(DESC_Desktop)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecAutostart} $(DESC_Autostart)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecVBCable} $(DESC_VBCable)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; ---------------------------------------------------------------------------------------------

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "${APP} needs 64-bit Windows 10 or 11."
    Abort
  ${EndIf}
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP "${APP} needs Windows 10 or 11."
    Abort
  ${EndIf}
  ; Pre-tick the VB-CABLE step only if the driver isn't installed yet.
  ${DisableX64FSRedirection}
  ${If} ${FileExists} "$WINDIR\System32\drivers\vbaudio_cable*.sys"
    !insertmacro UnselectSection ${SecVBCable}
  ${EndIf}
  ${EnableX64FSRedirection}
FunctionEnd

; ---------------------------------------------------------------------------------------------

Section "Uninstall"
  !insertmacro CloseMicMixer
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\${EXE}.old"
  Delete "$INSTDIR\${EXE}.update"
  Delete "$INSTDIR\micmixer.ico"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  Delete "$SMPROGRAMS\${OLDAPP}.lnk"
  Delete "$DESKTOP\${OLDAPP}.lnk"
  DeleteRegValue HKCU "${RUN_KEY}" "${OLDAPP}"
  DeleteRegKey HKCU "${UNINST_KEY}"
  ; Settings (%APPDATA%\MicMixer) are kept in case MicMixer is reinstalled.
SectionEnd
