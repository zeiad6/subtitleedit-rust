; NSIS installer for ZeidexSoft Subtitle Edit (Windows x64).
;
; Built by scripts/build_windows_installer.ps1, which passes VERSION, SRCDIR,
; OUTDIR and ROOTDIR with /D. The defaults below let `makensis` run from the
; repository root for a syntax check.
;
; The installer is unsigned: it has no Authenticode signature and no timestamp,
; so SmartScreen will show an unknown-publisher warning. Signing is tracked in
; AUDIT/WAVE21_BLOCKER_REGISTRY.md (D-019) and needs an owner-held certificate.

Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "x64.nsh"

!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef SRCDIR
  !define SRCDIR "..\..\target\release"
!endif
!ifndef OUTDIR
  !define OUTDIR "..\..\dist"
!endif
!ifndef ROOTDIR
  !define ROOTDIR "..\.."
!endif

!define APP_NAME "ZeidexSoft Subtitle Edit"
!define APP_SHORT_NAME "Subtitle Edit"
!define APP_PUBLISHER "ZeidexSoft"
!define APP_EXE "subtitle-edit-desktop.exe"
!define CLI_EXE "subtitle-edit-cli.exe"
!define APP_ID "ZeidexSoft.SubtitleEdit"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ZeidexSoft.SubtitleEdit"
!define INSTALLER_NAME "subtitle-edit-${VERSION}-windows-x64-setup.exe"

Name "${APP_NAME}"
OutFile "${OUTDIR}\${INSTALLER_NAME}"
InstallDir "$PROGRAMFILES64\ZeidexSoft\Subtitle Edit"
InstallDirRegKey HKLM "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
ShowInstDetails show
ShowUninstDetails show

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName" "${APP_NAME}"
VIAddVersionKey /LANG=1033 "FileDescription" "${APP_NAME} Setup"
VIAddVersionKey /LANG=1033 "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey /LANG=1033 "LegalCopyright" "MIT License"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"

!define MUI_ABORTWARNING
!define MUI_ICON "${ROOTDIR}\assets\branding\logo.ico"
!define MUI_UNICON "${ROOTDIR}\assets\branding\logo.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${ROOTDIR}\assets\branding\installer\wizard-banner.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "${ROOTDIR}\assets\branding\installer\header.bmp"
BrandingText "ZeidexSoft Subtitle Edit"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${ROOTDIR}\LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"
!define MUI_FINISHPAGE_SHOWREADME "$INSTDIR\README.md"
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Open the README"
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

!macro Assoc EXT
  WriteRegStr HKCR ".${EXT}" "" "${APP_ID}"
!macroend

!macro RemoveAssoc EXT
  ReadRegStr $0 HKCR ".${EXT}" ""
  ${If} $0 == "${APP_ID}"
    DeleteRegValue HKCR ".${EXT}" ""
  ${EndIf}
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "${APP_NAME} requires 64-bit Windows."
    Abort
  ${EndIf}
  SetRegView 64
  SetShellVarContext all
FunctionEnd

Function un.onInit
  SetRegView 64
  SetShellVarContext all
FunctionEnd

Section "Subtitle Edit (required)" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  SetOverwrite try
  File "${SRCDIR}\${APP_EXE}"
  File "${SRCDIR}\${CLI_EXE}"
  File "${ROOTDIR}\LICENSE"
  File "${ROOTDIR}\README.md"
  File "/oname=subtitle-edit.ico" "${ROOTDIR}\assets\branding\logo.ico"

  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateDirectory "$SMPROGRAMS\ZeidexSoft Subtitle Edit"
  CreateShortcut "$SMPROGRAMS\ZeidexSoft Subtitle Edit\${APP_SHORT_NAME}.lnk" \
    "$INSTDIR\${APP_EXE}" "" "$INSTDIR\subtitle-edit.ico" 0
  CreateShortcut "$SMPROGRAMS\ZeidexSoft Subtitle Edit\README.lnk" \
    "$INSTDIR\README.md" "" "$INSTDIR\subtitle-edit.ico" 0
  CreateShortcut "$SMPROGRAMS\ZeidexSoft Subtitle Edit\Uninstall.lnk" \
    "$INSTDIR\uninstall.exe"

  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\subtitle-edit.ico"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKLM "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "EstimatedSize" "$0"

  WriteRegStr HKCR "Applications\${APP_EXE}\shell\open\command" "" '"$INSTDIR\${APP_EXE}" "%1"'
  WriteRegStr HKCR "Applications\${APP_EXE}\DefaultIcon" "" "$INSTDIR\subtitle-edit.ico"
  WriteRegStr HKCR "Applications\${APP_EXE}\SupportedTypes" ".srt" ""
  WriteRegStr HKCR "Applications\${APP_EXE}\SupportedTypes" ".vtt" ""
  WriteRegStr HKCR "Applications\${APP_EXE}\SupportedTypes" ".ass" ""
  WriteRegStr HKCR "Applications\${APP_EXE}\SupportedTypes" ".ssa" ""
  WriteRegStr HKCR "Applications\${APP_EXE}\SupportedTypes" ".sub" ""
  WriteRegStr HKCR "Applications\${APP_EXE}\SupportedTypes" ".sbv" ""
  WriteRegStr HKCR "Applications\${APP_EXE}\SupportedTypes" ".lrc" ""
  WriteRegStr HKCR "Applications\${APP_EXE}\SupportedTypes" ".ttml" ""
  WriteRegStr HKCR "Applications\${APP_EXE}\SupportedTypes" ".dfxp" ""
  WriteRegStr HKCR "Applications\${APP_EXE}\SupportedTypes" ".smi" ""
  WriteRegStr HKCR "Applications\${APP_EXE}\SupportedTypes" ".scc" ""
  WriteRegStr HKCR "Applications\${APP_EXE}\SupportedTypes" ".stl" ""
SectionEnd

Section /o "Associate subtitle files (open with Subtitle Edit)" SecAssoc
  WriteRegStr HKCR "${APP_ID}" "" "Subtitle file"
  WriteRegStr HKCR "${APP_ID}\DefaultIcon" "" "$INSTDIR\subtitle-edit.ico"
  WriteRegStr HKCR "${APP_ID}\shell\open\command" "" '"$INSTDIR\${APP_EXE}" "%1"'
  !insertmacro Assoc srt
  !insertmacro Assoc vtt
  !insertmacro Assoc ass
  !insertmacro Assoc ssa
  !insertmacro Assoc sub
  !insertmacro Assoc sbv
  !insertmacro Assoc lrc
  !insertmacro Assoc ttml
  !insertmacro Assoc dfxp
  !insertmacro Assoc smi
  !insertmacro Assoc scc
  !insertmacro Assoc stl
SectionEnd

Section /o "Desktop shortcut" SecDesktop
  CreateShortcut "$DESKTOP\${APP_SHORT_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\subtitle-edit.ico" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} \
    "The desktop editor, the command-line tool, the licence and the README."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecAssoc} \
    "Associate .srt, .vtt, .ass, .ssa, .sub, .sbv, .lrc, .ttml, .dfxp, .smi, .scc and .stl files with Subtitle Edit. Existing associations are replaced and are not restored on uninstall."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} \
    "Create a shortcut on the desktop."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\${CLI_EXE}"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\subtitle-edit.ico"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\ZeidexSoft Subtitle Edit\${APP_SHORT_NAME}.lnk"
  Delete "$SMPROGRAMS\ZeidexSoft Subtitle Edit\README.lnk"
  Delete "$SMPROGRAMS\ZeidexSoft Subtitle Edit\Uninstall.lnk"
  RMDir "$SMPROGRAMS\ZeidexSoft Subtitle Edit"
  Delete "$DESKTOP\${APP_SHORT_NAME}.lnk"

  ; Only remove an extension mapping that still points at this installer's
  ; ProgID: an association the user changed to another application survives.
  !insertmacro RemoveAssoc srt
  !insertmacro RemoveAssoc vtt
  !insertmacro RemoveAssoc ass
  !insertmacro RemoveAssoc ssa
  !insertmacro RemoveAssoc sub
  !insertmacro RemoveAssoc sbv
  !insertmacro RemoveAssoc lrc
  !insertmacro RemoveAssoc ttml
  !insertmacro RemoveAssoc dfxp
  !insertmacro RemoveAssoc smi
  !insertmacro RemoveAssoc scc
  !insertmacro RemoveAssoc stl
  DeleteRegKey HKCR "${APP_ID}"
  DeleteRegKey HKCR "Applications\${APP_EXE}"

  DeleteRegKey HKLM "${UNINSTALL_KEY}"
SectionEnd
