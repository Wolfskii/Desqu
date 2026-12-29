; Per-user installer for a Desqu app. No administrator rights needed.
;   makensis /DAPP=Vials /DKEY=VialsApp /DEXEFILE=vials.exe /DEXTRA_ARGS=--live /DVERSION=0.4.0
;            /DEXE=<path to the exe> /DOUT=<setup exe> app.nsi       (scripts/package-app.ps1 does this)
; Silent install:   <setup>.exe /S            (optionally  /D=C:\some\folder  as the last argument)
; Silent uninstall: "<install folder>\uninstall.exe" /S
; The uninstaller never deletes the user's config. With /DDESKTOP_MENU_KEY=<registry key> it also removes
; that desktop right-click entry.

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef APP
  !error "pass /DAPP=<display name>"
!endif
!ifndef KEY
  !error "pass /DKEY=<letters and digits: names the registry entries>"
!endif
!ifndef EXEFILE
  !error "pass /DEXEFILE=<name of the exe once installed>"
!endif
!ifndef EXE
  !error "pass /DEXE=<path to the exe to pack>"
!endif
!ifndef OUT
  !define OUT "${APP}-setup.exe"
!endif
!ifndef EXTRA_ARGS
  !define EXTRA_ARGS ""
!endif

; Up to version 0.10 the programs, the folder and the entries had other names: an install that old is replaced.
!define OLD_KEY "${APP}Gpui"
!define OLD_UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${OLD_KEY}"
!searchreplace OLD_EXEFILE "${EXEFILE}" ".exe" "-gpui.exe"
!ifdef EXEFILE2
  !searchreplace OLD_EXEFILE2 "${EXEFILE2}" ".exe" "-gpui.exe"
!endif
!ifdef EXEFILE3
  !searchreplace OLD_EXEFILE3 "${EXEFILE3}" ".exe" "-gpui.exe"
!endif
!ifdef EXEFILE4
  !searchreplace OLD_EXEFILE4 "${EXEFILE4}" ".exe" "-gpui.exe"
!endif

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${KEY}"

Name "${APP} ${VERSION}"
OutFile "${OUT}"
Unicode true
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\${APP}"
InstallDirRegKey HKCU "Software\${KEY}" "InstallDir"
SetCompressor /SOLID lzma
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Desqu contributors"

Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

; Asks a running copy to quit (a second launch hands the action to the first one) and gives it a moment.
!macro QuitRunningCopy
  IfFileExists "$INSTDIR\${EXEFILE}" 0 +3
    nsExec::Exec '"$INSTDIR\${EXEFILE}" ${EXTRA_ARGS} --action=quit'
    Sleep 1500
!macroend

; A program the browser keeps running (the Screenbound Companion's host) cannot be overwritten, but Windows lets
; it be renamed: move it out of the way and clean up after the next restart.
!macro MoveAwayLocked id file
  IfFileExists "$INSTDIR\${file}" 0 done_${id}
  ClearErrors
  Delete "$INSTDIR\${file}"
  IfErrors 0 done_${id}
  Delete "$INSTDIR\${file}.old"
  Rename "$INSTDIR\${file}" "$INSTDIR\${file}.old"
  Delete /REBOOTOK "$INSTDIR\${file}.old"
  done_${id}:
!macroend

; Deletes a program that may need a moment to end (it puts the desktop back first): tries for ten seconds.
!macro DeleteOldProgram id file
  StrCpy $1 0
  again_${id}:
  ClearErrors
  Delete "$0\${file}"
  IfErrors 0 gone_${id}
  Sleep 500
  IntOp $1 $1 + 1
  IntCmp $1 20 0 again_${id} 0
  Delete /REBOOTOK "$0\${file}"
  gone_${id}:
!macroend

; Quits and removes an install of version 0.10 or older. The settings and the startup entry stay.
!macro ReplaceOldInstall
  ReadRegStr $0 HKCU "Software\${OLD_KEY}" "InstallDir"
  StrCmp $0 "" old_done
  IfFileExists "$0\${OLD_EXEFILE}" 0 old_entries
    nsExec::Exec '"$0\${OLD_EXEFILE}" ${EXTRA_ARGS} --action=quit'
    Pop $1
    Sleep 1500
  !insertmacro DeleteOldProgram p1 "${OLD_EXEFILE}"
  !ifdef OLD_EXEFILE2
    !insertmacro DeleteOldProgram p2 "${OLD_EXEFILE2}"
  !endif
  !ifdef OLD_EXEFILE3
    !insertmacro DeleteOldProgram p3 "${OLD_EXEFILE3}"
  !endif
  !ifdef OLD_EXEFILE4
    !insertmacro DeleteOldProgram p4 "${OLD_EXEFILE4}"
  !endif
  ; Same folder as this install: the rest is replaced below.
  StrCmp $0 $INSTDIR old_entries
  ; The browser's host may be in use by a browser: it goes at the next restart then.
  Delete /REBOOTOK "$0\desqu-browser-host.exe"
  Delete /REBOOTOK "$0\desqu-browser-host.exe.old"
  Delete "$0\uninstall.exe"
  ; Only when nothing else is in it.
  RMDir /REBOOTOK "$0"
  old_entries:
  Delete "$SMPROGRAMS\${APP} (GPUI).lnk"
  DeleteRegKey HKCU "Software\${OLD_KEY}"
  DeleteRegKey HKCU "${OLD_UNINSTALL_KEY}"
  old_done:
!macroend

Function .onInit
  ; An old install in a folder the user chose: this one goes there too, unless told otherwise.
  StrCmp $INSTDIR "$LOCALAPPDATA\Programs\${APP}" 0 init_done
  ReadRegStr $0 HKCU "Software\${OLD_KEY}" "InstallDir"
  StrCmp $0 "" init_done
  StrCmp $0 "$LOCALAPPDATA\Programs\${APP} GPUI" init_done
  StrCpy $INSTDIR $0
  init_done:
FunctionEnd

Section "Install"
  !insertmacro ReplaceOldInstall
  SetOutPath "$INSTDIR"
  !insertmacro QuitRunningCopy
  !insertmacro MoveAwayLocked host "desqu-browser-host.exe"
  File "${EXE}"
  ; Programs that travel with it (the Desqu shell carries its modules): /DEXE2=<path> /DEXEFILE2=<name>, up to 4.
  !ifdef EXE2
    File "${EXE2}"
  !endif
  !ifdef EXE3
    File "${EXE3}"
  !endif
  !ifdef EXE4
    File "${EXE4}"
  !endif
  !ifdef EXE5
    File "${EXE5}"
  !endif
  WriteUninstaller "$INSTDIR\uninstall.exe"
  ; The startup entry of version 0.10 or older, if there is one, becomes this version's.
  nsExec::Exec '"$INSTDIR\${EXEFILE}" --adopt-startup'
  Pop $1

  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${EXEFILE}" "${EXTRA_ARGS}" "$INSTDIR\${EXEFILE}" 0

  WriteRegStr HKCU "Software\${KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Desqu contributors"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${EXEFILE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  !insertmacro QuitRunningCopy
  ; Programs with something to undo first (Screenbound's browser entries): /DUNINSTALL_EXE=<name> /DUNINSTALL_ARGS=<arguments>.
  !ifdef UNINSTALL_EXE
    IfFileExists "$INSTDIR\${UNINSTALL_EXE}" 0 +2
      nsExec::Exec '"$INSTDIR\${UNINSTALL_EXE}" ${UNINSTALL_ARGS}'
  !endif
  Delete "$INSTDIR\${EXEFILE}"
  !ifdef EXEFILE2
    Delete "$INSTDIR\${EXEFILE2}"
  !endif
  !ifdef EXEFILE3
    Delete "$INSTDIR\${EXEFILE3}"
  !endif
  !ifdef EXEFILE4
    Delete "$INSTDIR\${EXEFILE4}"
  !endif
  !ifdef EXEFILE5
    Delete "$INSTDIR\${EXEFILE5}"
  !endif
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  ; What the app itself may have added: its start-with-Windows entry and, for Vials, the desktop's right-click entry.
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${KEY}"
  !ifdef DESKTOP_MENU_KEY
    DeleteRegKey HKCU "${DESKTOP_MENU_KEY}"
  !endif
  DeleteRegKey HKCU "Software\${KEY}"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
