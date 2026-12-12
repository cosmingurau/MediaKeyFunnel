; Custom NSIS hooks for Media Key Funnel (picked up automatically by electron-builder).
; When an older version is already installed, the one-click installer says "Updating" instead of "Installing".
!macro customHeader
  !include "WordFunc.nsh"
  !insertmacro VersionCompare
  ; electron-builder only includes these when no customCheckAppRunning exists, so we provide them ourselves
  !include "getProcessInfo.nsh"
  Var pid
  !ifndef BUILD_UNINSTALLER
    Var isUpgradeInstall
    Var oldVersionFound
  !endif
!macroend

!macro customInit
  StrCpy $isUpgradeInstall "0"
  ReadRegStr $oldVersionFound SHELL_CONTEXT "${UNINSTALL_REGISTRY_KEY}" "DisplayVersion"
  ${if} $oldVersionFound != ""
    ${VersionCompare} "$oldVersionFound" "${VERSION}" $R9
    ${if} $R9 == "2"   ; installed version is older than the one being installed
      StrCpy $isUpgradeInstall "1"
    ${endIf}
  ${endIf}
!macroend

; Runs right after the default "Installing, please wait..." text is set, so we can replace it for upgrades.
!macro customCheckAppRunning
  !ifndef BUILD_UNINSTALLER
    ${if} $isUpgradeInstall == "1"
    ${andIfNot} ${Silent}
      FindWindow $0 "#32770" "" $hwndparent
      FindWindow $0 "#32770" "" $hwndparent $0
      GetDlgItem $0 $0 1000
      SendMessage $0 ${WM_SETTEXT} 0 "STR:Updating Media Key Funnel to ${VERSION}, please wait..."
      DetailPrint "Updating from $oldVersionFound to ${VERSION}"
    ${endIf}
  !endif
  ; electron-builder 26+: the running-app check needs this variable set first (it is only set automatically when there is no custom macro)
  !insertmacro IS_POWERSHELL_AVAILABLE
  !insertmacro _CHECK_APP_RUNNING
!macroend

; Uninstall: also remove the sign-in task and entry that "Start with Windows" may have created.
!macro customUnInstall
  nsExec::Exec 'schtasks.exe /Delete /TN "Media Key Funnel" /F'
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "com.mediakeyfunnel.app"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Media Key Funnel"
!macroend
