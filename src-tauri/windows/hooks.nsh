; Custom steps for the Media Key Funnel installer and uninstaller.
; Included near the top of installer.nsi (bundle.windows.nsis.installerHooks). The macros are expanded later, where the
; template inserts them, so they may use the template's defines (PRODUCTNAME, VERSION, ...).
;
; The installer looks at the PC once and then says what it is about to do:
;   - an installed version (this one or the older Electron-based one): update, or fresh install (erases all app data)
;   - no installed version but settings left behind: keep them, or fresh install
;   - nothing: new installation

!include nsDialogs.nsh
!include LogicLib.nsh
!include WinMessages.nsh

Var MkfDetected     ; "1" once the PC has been looked at
Var MkfKind         ; "installed" | "settings" | "new"
Var MkfMode         ; "update" (keep data) | "fresh" (erase data)
Var MkfOldVersion   ; version of the installed copy, empty if unknown or none
Var MkfElectron     ; "1" when an Electron-based installation is present
Var MkfElectronVer
Var MkfCompare      ; 1 = we are newer, 0 = same, -1 = we are older
Var MkfAutostart    ; "1" when "Start with Windows" must be switched back on after replacing the Electron version
Var MkfRadioKeep
Var MkfRadioFresh
Var MkfHead         ; page texts, chosen at run time
Var MkfSub
Var MkfDone
Var MkfDoneText

!define MKF_UNROOT "Software\Microsoft\Windows\CurrentVersion\Uninstall"
!define MKF_RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define MKF_APPROVED "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"

; Removes one Electron-based installation whose uninstaller lives in ${DIR}. Silent; the settings in %APPDATA% are kept.
!macro MKF_REMOVE_ELECTRON DIR TAG
  IfFileExists "${DIR}\Uninstall ${PRODUCTNAME}.exe" 0 mkf_none_${TAG}
    DetailPrint "Removing the previous version from ${DIR}"
    ExecWait '"${DIR}\Uninstall ${PRODUCTNAME}.exe" /currentuser /S _?=${DIR}' $R9
    Delete "${DIR}\Uninstall ${PRODUCTNAME}.exe"
    RMDir "${DIR}"
  mkf_none_${TAG}:
!macroend

; Notes an Electron installation found in ${DIR} (and its version, read from the program if the registry gave none).
!macro MKF_SEE_ELECTRON DIR TAG
  IfFileExists "${DIR}\Uninstall ${PRODUCTNAME}.exe" 0 mkf_nosee_${TAG}
    StrCpy $MkfElectron "1"
    ${If} $MkfElectronVer == ""
    ${AndIf} ${FileExists} "${DIR}\${MAINBINARYNAME}.exe"
      GetDLLVersion "${DIR}\${MAINBINARYNAME}.exe" $R6 $R7
      IntOp $R3 $R6 >> 16
      IntOp $R4 $R6 & 0xFFFF
      IntOp $R5 $R7 >> 16
      StrCpy $MkfElectronVer "$R3.$R4.$R5"
    ${EndIf}
  mkf_nosee_${TAG}:
!macroend

!macro MKF_SETUP_PAGE

Function MkfDetect
  ${If} $MkfDetected == "1"
    Return
  ${EndIf}
  StrCpy $MkfDetected "1"
  StrCpy $MkfMode "update"
  StrCpy $MkfElectron ""
  StrCpy $MkfElectronVer ""
  Push $R0
  Push $R1
  Push $R2
  Push $R3
  Push $R4
  Push $R5
  Push $R6
  Push $R7

  ; The Electron builds are listed under a GUID, so they are recognised by their uninstaller file.
  StrCpy $R0 0
  mkf_look:
    EnumRegKey $R1 HKCU "${MKF_UNROOT}" $R0
    StrCmp $R1 "" mkf_look_done
    IntOp $R0 $R0 + 1
    StrCmp $R1 "${PRODUCTNAME}" mkf_look                       ; the entry written by this (Tauri) installer
    ReadRegStr $R2 HKCU "${MKF_UNROOT}\$R1" "InstallLocation"
    ${If} $R2 == ""
      ; no InstallLocation: take the folder from the uninstall command ("C:\...\Uninstall X.exe" /currentuser)
      ReadRegStr $R2 HKCU "${MKF_UNROOT}\$R1" "UninstallString"
      StrCpy $R3 $R2 1
      StrCmp $R3 '"' 0 mkf_look
      StrCpy $R2 $R2 "" 1
      ${StrLoc} $R3 $R2 '"' ">"
      StrCmp $R3 "" mkf_look
      StrCpy $R2 $R2 $R3
      ${GetParent} $R2 $R2
    ${EndIf}
    StrCmp $R2 "" mkf_look
    IfFileExists "$R2\Uninstall ${PRODUCTNAME}.exe" 0 mkf_look
      ReadRegStr $MkfElectronVer HKCU "${MKF_UNROOT}\$R1" "DisplayVersion"
      !insertmacro MKF_SEE_ELECTRON "$R2" reg
      Goto mkf_look
  mkf_look_done:
  !insertmacro MKF_SEE_ELECTRON "$LOCALAPPDATA\Programs\${PRODUCTNAME}" d1
  !insertmacro MKF_SEE_ELECTRON "$LOCALAPPDATA\Programs\media-key-funnel" d2

  ReadRegStr $MkfOldVersion HKCU "${MKF_UNROOT}\${PRODUCTNAME}" "DisplayVersion"
  ${If} $MkfOldVersion != ""
    StrCpy $MkfKind "installed"
  ${ElseIf} $MkfElectron == "1"
    StrCpy $MkfKind "installed"
    StrCpy $MkfOldVersion $MkfElectronVer
  ${ElseIf} ${FileExists} "$APPDATA\${PRODUCTNAME}\config.json"
    StrCpy $MkfKind "settings"
  ${Else}
    StrCpy $MkfKind "new"
  ${EndIf}

  StrCpy $MkfCompare 1
  ${If} $MkfKind == "installed"
  ${AndIf} $MkfOldVersion != ""
    nsis_tauri_utils::SemverCompare "${VERSION}" "$MkfOldVersion"
    Pop $MkfCompare
  ${EndIf}

  Pop $R7
  Pop $R6
  Pop $R5
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Pop $R0
FunctionEnd

; Leaves "1" on the stack if the program is running for this user, "0" if not.
Function MkfIsRunning
  Push $R9
  nsis_tauri_utils::FindProcessCurrentUser "${MAINBINARYNAME}.exe"
  Pop $R9
  ${If} $R9 = 0
    StrCpy $R9 "1"
  ${Else}
    StrCpy $R9 "0"
  ${EndIf}
  Exch $R9
FunctionEnd

; Page headings, status texts and the main button all follow the chosen mode.
Function MkfSetTexts
  Push $R0
  ${If} $MkfKind == "installed"
  ${AndIf} $MkfMode == "update"
    ${If} $MkfCompare = 1
      StrCpy $R0 "&Update"
      StrCpy $MkfHead "Updating ${PRODUCTNAME}"
      ${If} $MkfOldVersion != ""
        StrCpy $MkfSub "Version $MkfOldVersion to ${VERSION}. Your apps and settings are kept."
      ${Else}
        StrCpy $MkfSub "To version ${VERSION}. Your apps and settings are kept."
      ${EndIf}
      StrCpy $MkfDone "Update complete"
      StrCpy $MkfDoneText "${PRODUCTNAME} has been updated to version ${VERSION}. Your apps and settings were kept."
    ${ElseIf} $MkfCompare = 0
      StrCpy $R0 "&Reinstall"
      StrCpy $MkfHead "Reinstalling ${PRODUCTNAME}"
      StrCpy $MkfSub "Version ${VERSION}. Your apps and settings are kept."
      StrCpy $MkfDone "Reinstall complete"
      StrCpy $MkfDoneText "${PRODUCTNAME} ${VERSION} has been reinstalled. Your apps and settings were kept."
    ${Else}
      StrCpy $R0 "&Downgrade"
      StrCpy $MkfHead "Downgrading ${PRODUCTNAME}"
      StrCpy $MkfSub "Version $MkfOldVersion to ${VERSION}. Your apps and settings are kept."
      StrCpy $MkfDone "Downgrade complete"
      StrCpy $MkfDoneText "${PRODUCTNAME} is now version ${VERSION}. Your apps and settings were kept."
    ${EndIf}
  ${ElseIf} $MkfMode == "fresh"
    StrCpy $R0 "&Install"
    StrCpy $MkfHead "Fresh install of ${PRODUCTNAME}"
    StrCpy $MkfSub "Erasing the old data and installing version ${VERSION}."
    StrCpy $MkfDone "Fresh install complete"
    StrCpy $MkfDoneText "${PRODUCTNAME} ${VERSION} has been installed from scratch. All earlier data was erased."
  ${Else}
    StrCpy $R0 "&Install"
    StrCpy $MkfHead "Installing ${PRODUCTNAME}"
    StrCpy $MkfSub "Version ${VERSION}."
    StrCpy $MkfDone "Installation complete"
    StrCpy $MkfDoneText "${PRODUCTNAME} ${VERSION} has been installed."
  ${EndIf}
  ; a brand-new install goes on to choose a folder; everything else starts right away
  ${If} $MkfKind == "new"
    StrCpy $R0 "&Next >"
  ${EndIf}
  GetDlgItem $1 $HWNDPARENT 1
  SendMessage $1 ${WM_SETTEXT} 0 "STR:$R0"
  Pop $R0
FunctionEnd

Function MkfOnChoice
  Pop $0
  ${NSD_GetState} $MkfRadioFresh $0
  ${If} $0 = ${BST_CHECKED}
    StrCpy $MkfMode "fresh"
  ${Else}
    StrCpy $MkfMode "update"
  ${EndIf}
  Call MkfSetTexts
FunctionEnd

Function MkfPage
  Call MkfDetect
  ${If} $PassiveMode = 1
    Abort
  ${EndIf}

  ${If} $MkfKind == "installed"
    ${If} $MkfOldVersion == ""
      StrCpy $R1 "${PRODUCTNAME} is already installed."
      !insertmacro MUI_HEADER_TEXT "Update ${PRODUCTNAME}" "An installed copy was found."
    ${ElseIf} $MkfCompare = 1
      StrCpy $R1 "Version $MkfOldVersion is installed. This setup contains version ${VERSION}."
      !insertmacro MUI_HEADER_TEXT "Update ${PRODUCTNAME}" "An installed copy was found."
    ${ElseIf} $MkfCompare = 0
      StrCpy $R1 "Version ${VERSION} is already installed."
      !insertmacro MUI_HEADER_TEXT "Reinstall ${PRODUCTNAME}" "This version is already installed."
    ${Else}
      StrCpy $R1 "A newer version ($MkfOldVersion) is installed. This setup contains the older version ${VERSION}."
      !insertmacro MUI_HEADER_TEXT "Older version" "A newer copy is already installed."
    ${EndIf}
  ${ElseIf} $MkfKind == "settings"
    StrCpy $R1 "${PRODUCTNAME} is not installed, but settings from an earlier installation were found."
    !insertmacro MUI_HEADER_TEXT "Install ${PRODUCTNAME}" "New installation."
  ${Else}
    StrCpy $R1 "This is a new installation. ${PRODUCTNAME} ${VERSION} will be installed for your Windows account. No administrator rights are needed."
    !insertmacro MUI_HEADER_TEXT "Install ${PRODUCTNAME}" "New installation."
  ${EndIf}

  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  ${NSD_CreateLabel} 0 0 100% 24u "$R1"
  Pop $0

  StrCpy $MkfRadioKeep ""
  StrCpy $MkfRadioFresh ""
  ${If} $MkfKind != "new"
    ${If} $MkfKind == "settings"
      StrCpy $R2 "Install and keep those settings"
      StrCpy $R3 "Your apps, cycling shortcut and options come back."
    ${ElseIf} $MkfCompare = 1
      StrCpy $R2 "Update to version ${VERSION} (recommended)"
      StrCpy $R3 "Keeps your apps, cycling shortcut and options."
    ${ElseIf} $MkfCompare = 0
      StrCpy $R2 "Reinstall and keep my settings"
      StrCpy $R3 "Keeps your apps, cycling shortcut and options."
    ${Else}
      StrCpy $R2 "Replace it with version ${VERSION} and keep my settings"
      StrCpy $R3 "Keeps your apps, cycling shortcut and options."
    ${EndIf}
    ${NSD_CreateRadioButton} 0 30u 100% 12u "$R2"
    Pop $MkfRadioKeep
    ${NSD_CreateLabel} 12u 43u -12u 12u "$R3"
    Pop $0
    ${NSD_CreateRadioButton} 0 62u 100% 12u "Fresh install"
    Pop $MkfRadioFresh
    ${NSD_CreateLabel} 12u 75u -12u 20u "Erases all ${PRODUCTNAME} data (apps, shortcut, options and log) and starts over."
    Pop $0
    ${If} $MkfMode == "fresh"
      ${NSD_Check} $MkfRadioFresh
    ${Else}
      ${NSD_Check} $MkfRadioKeep
    ${EndIf}
    ${NSD_OnClick} $MkfRadioKeep MkfOnChoice
    ${NSD_OnClick} $MkfRadioFresh MkfOnChoice
  ${EndIf}

  Call MkfIsRunning
  Pop $0
  ${If} $0 == "1"
    ${NSD_CreateLabel} 0 -20u 100% 20u "${PRODUCTNAME} is running right now. You will be asked before it is closed."
    Pop $0
  ${EndIf}

  Call MkfSetTexts
  nsDialogs::Show
FunctionEnd

Function MkfPageLeave
  Call MkfIsRunning
  Pop $0
  ${If} $MkfMode == "fresh"
    StrCpy $1 ""
    ${If} $0 == "1"
      StrCpy $1 "$\n$\nThe running ${PRODUCTNAME} will be closed first."
    ${EndIf}
    MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "A fresh install permanently erases your ${PRODUCTNAME} apps, shortcut and options.$1$\n$\nContinue?" /SD IDOK IDOK mkf_ok
    Abort
  ${ElseIf} $0 == "1"
    MessageBox MB_OKCANCEL|MB_ICONQUESTION "${PRODUCTNAME} is running.$\n$\nClose it now and continue?" /SD IDOK IDOK mkf_ok
    Abort
  ${EndIf}
  mkf_ok:
FunctionEnd

; The folder is only asked for on a brand-new installation; an update stays where the program is.
Function MkfDirectoryPre
  Call MkfDetect
  ${If} $PassiveMode = 1
  ${OrIf} $MkfKind == "installed"
    Abort
  ${EndIf}
FunctionEnd

; The folder page is the last question, so its button says what it does.
Function MkfDirectoryShow
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:&Install"
FunctionEnd

Page custom MkfPage MkfPageLeave
!macroend

!macro NSIS_HOOK_PREINSTALL
  Push $R0
  Push $R1
  Push $R2
  Push $R8
  Push $R9
  Call MkfDetect
  ${If} $MkfHead == ""
    DetailPrint "Installing ${PRODUCTNAME} ${VERSION}"
  ${Else}
    DetailPrint "$MkfHead: $MkfSub"
  ${EndIf}

  ; 1. Close any running copy (the person agreed on the first page; the Electron version has the same file name).
  nsExec::Exec 'taskkill.exe /F /T /IM "${MAINBINARYNAME}.exe"'
  Pop $R9
  StrCpy $R0 0
  mkf_wait:
    Call MkfIsRunning
    Pop $R9
    ${If} $R9 == "1"
    ${AndIf} $R0 < 25
      IntOp $R0 $R0 + 1
      Sleep 200
      Goto mkf_wait
    ${EndIf}
  Sleep 400

  ; 2. Replacing the Electron version: its uninstaller removes "Start with Windows", so remember it and restore it afterwards.
  StrCpy $MkfAutostart ""
  ${If} $MkfElectron == "1"
    nsExec::ExecToStack 'schtasks.exe /Query /TN "${PRODUCTNAME}"'
    Pop $R8
    Pop $R9
    ${If} $R8 == "0"
      StrCpy $MkfAutostart "1"
    ${EndIf}
    ReadRegStr $R8 HKCU "${MKF_RUNKEY}" "${PRODUCTNAME}"
    ${If} $R8 != ""
      StrCpy $MkfAutostart "1"
    ${EndIf}
    ReadRegStr $R8 HKCU "${MKF_RUNKEY}" "${BUNDLEID}"
    ${If} $R8 != ""
      StrCpy $MkfAutostart "1"
    ${EndIf}

    ; 3. Remove it: first through its entry in the list of installed programs, then from the usual folders.
    StrCpy $R0 0
    mkf_scan:
      EnumRegKey $R1 HKCU "${MKF_UNROOT}" $R0
      StrCmp $R1 "" mkf_scan_done
      IntOp $R0 $R0 + 1
      StrCmp $R1 "${PRODUCTNAME}" mkf_scan                       ; this installer's own entry
      ReadRegStr $R2 HKCU "${MKF_UNROOT}\$R1" "InstallLocation"
      ${If} $R2 == ""
        ReadRegStr $R2 HKCU "${MKF_UNROOT}\$R1" "UninstallString"
        StrCpy $R8 $R2 1
        StrCmp $R8 '"' 0 mkf_scan
        StrCpy $R2 $R2 "" 1
        ${StrLoc} $R8 $R2 '"' ">"
        StrCmp $R8 "" mkf_scan
        StrCpy $R2 $R2 $R8
        ${GetParent} $R2 $R2
      ${EndIf}
      StrCmp $R2 "" mkf_scan
      IfFileExists "$R2\Uninstall ${PRODUCTNAME}.exe" 0 mkf_scan
        !insertmacro MKF_REMOVE_ELECTRON "$R2" scan
        DeleteRegKey HKCU "${MKF_UNROOT}\$R1"
        StrCpy $R0 0                                             ; the list changed: start over
        Goto mkf_scan
    mkf_scan_done:
    !insertmacro MKF_REMOVE_ELECTRON "$LOCALAPPDATA\Programs\${PRODUCTNAME}" dir1
    !insertmacro MKF_REMOVE_ELECTRON "$LOCALAPPDATA\Programs\media-key-funnel" dir2

    nsExec::Exec 'schtasks.exe /Delete /TN "${PRODUCTNAME}" /F'
    Pop $R9
    DeleteRegValue HKCU "${MKF_RUNKEY}" "${BUNDLEID}"
  ${EndIf}

  ; 4. Fresh install: erase everything the program ever stored.
  ${If} $MkfMode == "fresh"
    DetailPrint "Erasing earlier settings and data"
    StrCpy $MkfAutostart ""
    nsExec::Exec 'schtasks.exe /Delete /TN "${PRODUCTNAME}" /F'
    Pop $R9
    DeleteRegValue HKCU "${MKF_RUNKEY}" "${PRODUCTNAME}"
    DeleteRegValue HKCU "${MKF_RUNKEY}" "${BUNDLEID}"
    DeleteRegValue HKCU "${MKF_APPROVED}" "${PRODUCTNAME}"
    RMDir /r "$APPDATA\${PRODUCTNAME}"
    RMDir /r "$LOCALAPPDATA\${PRODUCTNAME}\webview"
    ${If} ${FileExists} "$APPDATA\${PRODUCTNAME}\config.json"
      Abort "The old settings could not be erased. Close ${PRODUCTNAME} and run this setup again."
    ${EndIf}
  ${EndIf}

  Pop $R9
  Pop $R8
  Pop $R2
  Pop $R1
  Pop $R0
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; "Start with Windows" was on in the old version: switch it back on for this one (the program upgrades it to a sign-in task on its first run).
  ${If} $MkfAutostart == "1"
    WriteRegStr HKCU "${MKF_RUNKEY}" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --hidden'
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; "Start with Windows" may have created a sign-in task and/or a sign-in entry. An update keeps them.
  ${If} $UpdateMode <> 1
    nsExec::Exec 'schtasks.exe /Delete /TN "${PRODUCTNAME}" /F'
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "${PRODUCTNAME}"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    ; the web view's cache is disposable; settings are only removed when the box on the uninstall page is ticked
    RMDir /r "$LOCALAPPDATA\${PRODUCTNAME}\webview"
    ${If} $DeleteAppDataCheckboxState = 1
      RMDir /r "$APPDATA\${PRODUCTNAME}"
      RMDir /r "$LOCALAPPDATA\${PRODUCTNAME}"
    ${EndIf}
  ${EndIf}
!macroend
