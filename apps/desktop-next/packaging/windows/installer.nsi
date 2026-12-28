; The installer for Windows of the app that takes the place of today's. For the current user only, so it asks for no
; administrator. It has the folder, the program's name, the Start menu entry, the entry in Settings > Apps, the login item
; and the nexus:// handler of the app before it (apps/desktop/packaging/windows/installer.nsi), so either is installed
; over the other and there is one Nexus.
;
;   makensis /DVERSION=<version> /DSTAGE=<folder with the program> /DICON=<icon.ico> /DOUTFILE=<out> installer.nsi
;
; Two updaters run it and quit: today's app as `/S /UPDATE`, and this app as `--updated /S --force-run`, or without
; `--force-run` when the person only quit. The new files are unpacked beside the folder first, while the app that is
; there still works. Then the folders change places. If any of it fails, the old one is put back and started again.

Unicode true
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "MUI2.nsh"
; A trial is packed quickly: /DPLAIN.
!ifdef PLAIN
  SetCompressor zlib
!else
  SetCompressor /SOLID lzma
  SetCompressorDictSize 64
!endif

!define APP "Nexus"
!define EXE "nexus-desktop-gpui.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\NexusGPUI"
!define OLD_EXE "nexus-desktop.exe"
!define OLD_UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Nexus"
!define OLD_KEY "Software\Nexus\Nexus"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define LOGIN_ITEM "Nexus"
!define AUTOSTART '"$INSTDIR\${EXE}" --autostart'
!define SCHEME_KEY "Software\Classes\nexus"
!define SCHEME_COMMAND '"$INSTDIR\${EXE}" "%1"'
!define NEXT_DIR "$INSTDIR.next"
!define BEFORE_DIR "$INSTDIR.before"

Var Update
Var Start

Name "${APP}"
OutFile "${OUTFILE}"
Icon "${ICON}"
UninstallIcon "${ICON}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\${APP}"
ShowInstDetails nevershow
ShowUninstDetails nevershow
AllowSkipFiles off

; No folder choice: install and uninstall remove the whole folder, which must only ever be the app's own.
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipUpdateFinish
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Run Nexus"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  StrCpy $Update 0
  StrCpy $Start 0
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  ${IfNot} ${Errors}
    StrCpy $Update 1
    StrCpy $Start 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "--updated" $R1
  ${IfNot} ${Errors}
    StrCpy $Update 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "--force-run" $R1
  ${IfNot} ${Errors}
    StrCpy $Start 1
  ${EndIf}
  ; It is always this folder: whoever passes another one would have it removed.
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${APP}"
FunctionEnd

Function SkipUpdateFinish
  ${If} $Update == 1
    Abort
  ${EndIf}
FunctionEnd

Function StartIt
  ${If} $Start == 1
    SetOutPath "$INSTDIR"
    Exec '"$INSTDIR\${EXE}"'
  ${EndIf}
FunctionEnd

; Unpacking failed (a full disk, a damaged file): the app that was there was not touched. It may have quit for this.
Function .onInstFailed
  SetOutPath "$TEMP"
  RMDir /r "${NEXT_DIR}"
  Call StartIt
FunctionEnd

Section "Install"
  ; What an earlier try left. Of the folder before, only when there is one in its place: else that is the app.
  RMDir /r "${NEXT_DIR}"
  ${IfNot} ${FileExists} "$INSTDIR\${EXE}"
  ${AndIf} ${FileExists} "${BEFORE_DIR}\${EXE}"
    RMDir /r "$INSTDIR"
    Rename "${BEFORE_DIR}" "$INSTDIR"
  ${EndIf}
  RMDir /r "${BEFORE_DIR}"

  SetOutPath "${NEXT_DIR}"
  File /r "${STAGE}\*.*"
  File "/oname=icon.ico" "${ICON}"
  WriteUninstaller "${NEXT_DIR}\uninstall.exe"
  SetOutPath "$TEMP"

  ; The app quits by itself after it starts this. Whatever still runs from the folder keeps it from moving.
  StrCpy $R3 0
  ${Do}
    nsExec::Exec 'taskkill /IM "${EXE}" /F'
    Pop $0
    nsExec::Exec 'taskkill /IM "${OLD_EXE}" /F'
    Pop $0
    ${IfNot} ${FileExists} "$INSTDIR\*.*"
      ${ExitDo}
    ${EndIf}
    ClearErrors
    Rename "$INSTDIR" "${BEFORE_DIR}"
    ${IfNot} ${Errors}
      ${ExitDo}
    ${EndIf}
    IntOp $R3 $R3 + 1
    ${If} $R3 > 40
      DetailPrint "Nexus is still in use."
      SetErrorLevel 5
      Abort
    ${EndIf}
    Sleep 500
  ${Loop}
  ; A virus scanner may still read what was just written.
  StrCpy $R3 0
  ${Do}
    ClearErrors
    Rename "${NEXT_DIR}" "$INSTDIR"
    ${IfNot} ${Errors}
      ${ExitDo}
    ${EndIf}
    IntOp $R3 $R3 + 1
    ${If} $R3 > 40
      Rename "${BEFORE_DIR}" "$INSTDIR"
      SetErrorLevel 6
      Abort
    ${EndIf}
    Sleep 500
  ${Loop}

  ; An older Nexus install (0.10.x and before) in this folder: its Apps entry would run this app's uninstaller, and its
  ; desktop shortcut would open a program that is gone.
  ${If} ${FileExists} "${BEFORE_DIR}\${OLD_EXE}"
    DeleteRegKey HKCU "${OLD_UNINSTALL_KEY}"
    DeleteRegKey HKCU "${OLD_KEY}"
    ${If} ${FileExists} "$DESKTOP\${APP}.lnk"
      CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\icon.ico"
    ${EndIf}
  ${EndIf}
  RMDir /r "$LOCALAPPDATA\Programs\Nexus GPUI"
  Delete "$SMPROGRAMS\Nexus GPUI.lnk"
  RMDir /r "${BEFORE_DIR}"

  SetOutPath "$INSTDIR"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Nexus"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ; A login item that is on starts this one. Off stays off.
  ReadRegStr $R2 HKCU "${RUN_KEY}" "${LOGIN_ITEM}"
  ${If} $R2 != ""
    WriteRegStr HKCU "${RUN_KEY}" "${LOGIN_ITEM}" '${AUTOSTART}'
  ${EndIf}
  WriteRegStr HKCU "${SCHEME_KEY}" "" "URL:Nexus protocol"
  WriteRegStr HKCU "${SCHEME_KEY}" "URL Protocol" ""
  WriteRegStr HKCU "${SCHEME_KEY}\DefaultIcon" "" '"$INSTDIR\${EXE}",0'
  WriteRegStr HKCU "${SCHEME_KEY}\shell\open\command" "" '${SCHEME_COMMAND}'
  Call StartIt
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /IM "${EXE}" /F'
  Pop $0
  Delete "$SMPROGRAMS\${APP}.lnk"
  ReadRegStr $R2 HKCU "${RUN_KEY}" "${LOGIN_ITEM}"
  ${If} $R2 == '${AUTOSTART}'
    DeleteRegValue HKCU "${RUN_KEY}" "${LOGIN_ITEM}"
  ${EndIf}
  ReadRegStr $R2 HKCU "${SCHEME_KEY}\shell\open\command" ""
  ${If} $R2 == '${SCHEME_COMMAND}'
    DeleteRegKey HKCU "${SCHEME_KEY}"
  ${EndIf}
  RMDir /r "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
