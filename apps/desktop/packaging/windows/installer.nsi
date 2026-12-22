; Nexus's Windows installer, built by packaging/package.ps1 with NSIS (makensis). It installs for the current user
; only, so it asks for no administrator rights: the app in %LOCALAPPDATA%\Programs\Nexus, a Start menu shortcut, and an
; uninstaller listed in Settings > Apps. Solid LZMA compression keeps the download small.
;
; package.ps1 defines VERSION, STAGE (the folder with the exe and CEF's files), ICON and OUTFILE, and THIN for the thin
; installer, whose STAGE has no CEF files.
;
; The app's updater (crates/nexus-desktop-services/src/updates/install.rs) runs it as `setup.exe /S /UPDATE` and quits.
; /UPDATE waits for that copy to close, then starts the new version when the install is done. The thin installer runs
; as `/S /CHECKCEF` first, then as `/S /UPDATE /KEEPCEF` (THIN, below).
;
; Builds before the rename were "Nexus GPUI", in %LOCALAPPDATA%\Programs\Nexus GPUI. Install removes that folder and its
; shortcut. The uninstall key keeps its old name, NexusGPUI, so Settings > Apps lists one entry, not two.
;
; An older Nexus install (0.10.x and before, per user) used this same folder, as "Nexus". Install takes its place: it stops nexus-desktop.exe, drops its Apps entry and its own registry key, and
; points its desktop shortcut, login item (Run\Nexus, shared by name with this app) and nexus:// handler at this exe.
; Its data folder and sign-in stay.

Unicode true
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "MUI2.nsh"
SetCompressor /SOLID lzma
SetCompressorDictSize 64

!define APP "Nexus"
!define LEGACY_APP "Nexus GPUI"
!define EXE "nexus-desktop-gpui.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\NexusGPUI"
!define OLD_EXE "nexus-desktop.exe"
!define OLD_UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Nexus"
!define OLD_KEY "Software\Nexus\Nexus"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
; The login item's name and argument (nexus-desktop-core's LOGIN_ITEM and AUTOSTART_ARG). auto-launch 0.6 writes the
; path unquoted (AUTOSTART_APP); the installer quotes it, which survives a space in the user's folder.
!define LOGIN_ITEM "Nexus"
!define AUTOSTART '"$INSTDIR\${EXE}" --autostart'
!define AUTOSTART_APP '$INSTDIR\${EXE} --autostart'
!define SCHEME_KEY "Software\Classes\nexus"
!define SCHEME_COMMAND '"$INSTDIR\${EXE}" "%1"'

Var Update

Name "${APP}"
OutFile "${OUTFILE}"
Icon "${ICON}"
UninstallIcon "${ICON}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\${APP}"
ShowInstDetails nevershow
ShowUninstDetails nevershow

; No folder choice: install and uninstall remove the whole folder, which must only ever be the app's own.
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipUpdateFinish
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Run Nexus"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

!ifdef THIN
; The thin installer (package.ps1 defines THIN and CEF_ID, the first line of its cef-version.txt) lacks CEF's files. It
; installs only over an install whose cef-version.txt has the same id, and keeps that install's CEF files:
;   /S /CHECKCEF          check the installed id and exit, changing nothing. The updater runs this before it quits.
;   /S /UPDATE /KEEPCEF   the update: move the CEF files aside, replace the app's own files, put the CEF files back.
; Exit codes: CEF_MISMATCH when the installed id differs or is missing (the updater then takes the full package), and
; CEF_MOVE_FAILED when a CEF file could not be moved aside or back. Without either option it installs nothing.
!include "WordFunc.nsh"
!define CEF_MISMATCH 3
!define CEF_MOVE_FAILED 4
; Beside the install folder, on its volume, so each move is a rename.
!define CEF_KEEP "$INSTDIR.cef"

Function .onInit
  ${GetParameters} $R5
  ClearErrors
  ${GetOptions} $R5 "/CHECKCEF" $R6
  ${IfNot} ${Errors}
    Call InstalledCef
    ${If} $R0 == "${CEF_ID}"
      SetErrorLevel 0
    ${Else}
      SetErrorLevel ${CEF_MISMATCH}
    ${EndIf}
    Quit
  ${EndIf}
  ClearErrors
  ${GetOptions} $R5 "/KEEPCEF" $R6
  ${If} ${Errors}
    MessageBox MB_ICONSTOP "This installer only updates Nexus. Download the full installer." /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}
  Call InstalledCef
  ${If} $R0 != "${CEF_ID}"
    ; Nothing changed. The app quits after it starts this installer: start it again.
    Sleep 3000
    Exec '"$INSTDIR\${EXE}"'
    SetErrorLevel ${CEF_MISMATCH}
    Quit
  ${EndIf}
FunctionEnd

; $R0: the id on the first line of the installed cef-version.txt, or "" without one.
Function InstalledCef
  StrCpy $R0 ""
  ClearErrors
  FileOpen $0 "$INSTDIR\cef-version.txt" r
  ${IfNot} ${Errors}
    FileRead $0 $R0
    FileClose $0
    Push $R0
    Call TrimNewline
    Pop $R0
  ${EndIf}
FunctionEnd

; The string on the stack without its trailing line breaks.
Function TrimNewline
  Exch $1
  Push $2
  ${Do}
    StrCpy $2 $1 1 -1
    ${If} $2 == "$\n"
    ${OrIf} $2 == "$\r"
      StrCpy $1 $1 -1
    ${Else}
      ${ExitDo}
    ${EndIf}
  ${Loop}
  Pop $2
  Exch $1
FunctionEnd

; Move each CEF file that $INSTDIR\cef-version.txt lists from folder $R1 to folder $R2. $R3 is 1 when one did not move.
; A file that is not in $R1 is skipped, so moving back after a partial move aside restores what moved.
Function MoveCef
  StrCpy $R3 0
  ClearErrors
  FileOpen $0 "$INSTDIR\cef-version.txt" r
  ${If} ${Errors}
    StrCpy $R3 1
    Return
  ${EndIf}
  FileRead $0 $1
  ${Do}
    ClearErrors
    FileRead $0 $1
    ${If} ${Errors}
      ${ExitDo}
    ${EndIf}
    ; `<sha256>  <path>`: the path starts after the 64 hex digits and two spaces.
    StrCpy $1 $1 "" 66
    Push $1
    Call TrimNewline
    Pop $1
    ${WordReplace} $1 "/" "\" "+" $1
    ${If} ${FileExists} "$R1\$1"
      ${GetParent} "$R2\$1" $2
      CreateDirectory $2
      ClearErrors
      Rename "$R1\$1" "$R2\$1"
      ${If} ${Errors}
        StrCpy $R3 1
      ${EndIf}
    ${EndIf}
  ${Loop}
  FileClose $0
FunctionEnd

; Before the app's own files go: move the CEF files aside. If one does not move, put back those that did, start the
; installed app again and stop.
Function KeepCefAside
  RMDir /r "${CEF_KEEP}"
  StrCpy $R1 "$INSTDIR"
  StrCpy $R2 "${CEF_KEEP}"
  Call MoveCef
  ${If} $R3 == 1
    Call PutCefBack
    Exec '"$INSTDIR\${EXE}"'
    SetErrorLevel ${CEF_MOVE_FAILED}
    Quit
  ${EndIf}
FunctionEnd

; After the new files are in: put the CEF files back, by the new cef-version.txt, which lists the same files.
Function PutCefBack
  StrCpy $R1 "${CEF_KEEP}"
  StrCpy $R2 "$INSTDIR"
  Call MoveCef
  ${If} $R3 == 1
    ; The kept files stay beside the folder, so nothing is lost; the next full update replaces both.
    SetErrorLevel ${CEF_MOVE_FAILED}
  ${Else}
    RMDir /r "${CEF_KEEP}"
  ${EndIf}
FunctionEnd
!endif

Function SkipUpdateFinish
  ; /UPDATE already starts Nexus from the install section.
  ${If} $Update == 1
    Abort
  ${EndIf}
FunctionEnd

Section "Install"
  StrCpy $Update 0
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  ${IfNot} ${Errors}
    StrCpy $Update 1
    ; The app quits on its own after it starts this installer: give it time before the kill below.
    Sleep 3000
  ${EndIf}
  ; A running copy holds its files open, an older Nexus install's too.
  nsExec::Exec 'taskkill /IM "${EXE}" /F'
  nsExec::Exec 'taskkill /IM "${OLD_EXE}" /F'
  ; The install from before the rename, so two copies never sit side by side.
  RMDir /r "$LOCALAPPDATA\Programs\${LEGACY_APP}"
  Delete "$SMPROGRAMS\${LEGACY_APP}.lnk"
  ; An older Nexus install (0.10.x and before) in this folder: its Apps entry would run this app's uninstaller, and
  ; its desktop shortcut would open the exe deleted below.
  ${If} ${FileExists} "$INSTDIR\${OLD_EXE}"
    DeleteRegKey HKCU "${OLD_UNINSTALL_KEY}"
    DeleteRegKey HKCU "${OLD_KEY}"
    ${If} ${FileExists} "$DESKTOP\${APP}.lnk"
      CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\icon.ico"
    ${EndIf}
  ${EndIf}
  ; Files of an older version must not linger beside the new ones. The thin installer keeps CEF's files (.onInit
  ; checked that they are the CEF it needs).
!ifdef THIN
  Call KeepCefAside
!endif
  RMDir /r "$INSTDIR"
  SetOutPath "$INSTDIR"
  File /r "${STAGE}\*.*"
!ifdef THIN
  Call PutCefBack
!endif
  File "/oname=icon.ico" "${ICON}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Nexus"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ; A login item that is on, maybe still pointing at an older install's exe, now starts this one. Off stays off.
  ReadRegStr $R2 HKCU "${RUN_KEY}" "${LOGIN_ITEM}"
  ${If} $R2 != ""
    WriteRegStr HKCU "${RUN_KEY}" "${LOGIN_ITEM}" '${AUTOSTART}'
  ${EndIf}
  ; nexus:// links (services/links.rs reads them from the arguments).
  WriteRegStr HKCU "${SCHEME_KEY}" "" "URL:Nexus protocol"
  WriteRegStr HKCU "${SCHEME_KEY}" "URL Protocol" ""
  WriteRegStr HKCU "${SCHEME_KEY}\DefaultIcon" "" '"$INSTDIR\${EXE}",0'
  WriteRegStr HKCU "${SCHEME_KEY}\shell\open\command" "" '${SCHEME_COMMAND}'
  ${If} $Update == 1
    Exec '"$INSTDIR\${EXE}"'
  ${EndIf}
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /IM "${EXE}" /F'
  Delete "$SMPROGRAMS\${APP}.lnk"
  ; The login item and the nexus:// handler, only while they still start this exe.
  ReadRegStr $R2 HKCU "${RUN_KEY}" "${LOGIN_ITEM}"
  ${If} $R2 == '${AUTOSTART}'
  ${OrIf} $R2 == '${AUTOSTART_APP}'
    DeleteRegValue HKCU "${RUN_KEY}" "${LOGIN_ITEM}"
  ${EndIf}
  ReadRegStr $R2 HKCU "${SCHEME_KEY}\shell\open\command" ""
  ${If} $R2 == '${SCHEME_COMMAND}'
    DeleteRegKey HKCU "${SCHEME_KEY}"
  ${EndIf}
  RMDir /r "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
