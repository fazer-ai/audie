; The app was called "fazer.ai reader" up to 0.3.2. Tauri's NSIS template keys
; the install folder, the uninstall entry and the shortcuts on the product
; name, so an update from one of those versions would install a second app next
; to the old one. These hooks uninstall the old one first and bring back the
; shortcuts it had. The old uninstaller keeps the app data when it is silent.
;
; The old app may also have come from the MSI: the in-app update always runs
; this NSIS setup, and the template replaces an MSI install only when its
; DisplayName is the current product name.

!define FORMER_PRODUCTNAME "fazer.ai reader"
!define FORMER_UNINSTALL "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"

Var FormerDir
Var FormerStartMenu
Var FormerDesktop
Var FormerTries
Var FormerExit
Var FormerIndex
Var FormerProduct
Var FormerValue

!macro NSIS_HOOK_PREINSTALL
  StrCpy $FormerStartMenu 0
  StrCpy $FormerDesktop 0
  ReadRegStr $FormerDir SHCTX "${MANUKEY}\${FORMER_PRODUCTNAME}" ""
  ${If} $FormerDir != ""
  ${AndIf} $FormerDir != $INSTDIR
  ${AndIf} ${FileExists} "$FormerDir\uninstall.exe"
    ${If} ${FileExists} "$SMPROGRAMS\${FORMER_PRODUCTNAME}.lnk"
      StrCpy $FormerStartMenu 1
    ${EndIf}
    ${If} ${FileExists} "$DESKTOP\${FORMER_PRODUCTNAME}.lnk"
      StrCpy $FormerDesktop 1
    ${EndIf}
    DetailPrint "Removing ${FORMER_PRODUCTNAME}"
    ; With _?= the uninstaller runs in place, so ExecWait really waits, and it
    ; cannot delete itself: that is left to the loop after it.
    StrCpy $FormerExit 1
    ExecWait '"$FormerDir\uninstall.exe" /S _?=$FormerDir' $FormerExit
    ; When it fails, the old app stays whole, with its uninstaller and its entry
    ; in Installed apps, so the person or a later update can still remove it.
    ${If} $FormerExit = 0
      ; Windows may hold the file for a moment after the process ends, so try for
      ; up to 10 seconds. RMDir without /r only removes an empty folder: a file
      ; the person put there stays.
      StrCpy $FormerTries 0
      ${Do}
        Delete "$FormerDir\uninstall.exe"
        RMDir "$FormerDir"
        ${IfNot} ${FileExists} "$FormerDir\*.*"
          ${ExitDo}
        ${EndIf}
        Sleep 500
        IntOp $FormerTries $FormerTries + 1
      ${LoopUntil} $FormerTries >= 20
      DeleteRegKey SHCTX "${MANUKEY}\${FORMER_PRODUCTNAME}"
    ${EndIf}
  ${EndIf}

  StrCpy $FormerIndex 0
  ${Do}
    EnumRegKey $FormerProduct HKLM "${FORMER_UNINSTALL}" $FormerIndex
    ${If} $FormerProduct == ""
      ${ExitDo}
    ${EndIf}
    IntOp $FormerIndex $FormerIndex + 1
    ReadRegStr $FormerValue HKLM "${FORMER_UNINSTALL}\$FormerProduct" "DisplayName"
    ${If} $FormerValue != "${FORMER_PRODUCTNAME}"
      ${Continue}
    ${EndIf}
    ReadRegStr $FormerValue HKLM "${FORMER_UNINSTALL}\$FormerProduct" "Publisher"
    ${If} $FormerValue != "${MANUFACTURER}"
      ${Continue}
    ${EndIf}
    ReadRegDWORD $FormerValue HKLM "${FORMER_UNINSTALL}\$FormerProduct" "WindowsInstaller"
    ${If} $FormerValue <> 1
      ${Continue}
    ${EndIf}
    ; An MSI is installed for every user, so its shortcuts are the shared ones.
    ; The Start menu one is always created here, as the template does when it
    ; replaces an MSI install.
    StrCpy $FormerStartMenu 1
    SetShellVarContext all
    ${If} ${FileExists} "$DESKTOP\${FORMER_PRODUCTNAME}.lnk"
      StrCpy $FormerDesktop 1
    ${EndIf}
    !insertmacro SetContext
    DetailPrint "Removing ${FORMER_PRODUCTNAME}"
    ; Removing it needs an administrator. Windows asks for one with /passive and
    ; cannot ask with /quiet. If the person refuses, the old app stays whole.
    ${If} ${Silent}
      ExecWait '"$SYSDIR\msiexec.exe" /x $FormerProduct /quiet /norestart'
    ${Else}
      ExecWait '"$SYSDIR\msiexec.exe" /x $FormerProduct /passive /norestart'
    ${EndIf}
    ${ExitDo}
  ${Loop}
!macroend

; An update creates no shortcuts of its own (see CreateOrUpdate*Shortcut in the
; template), so the ones the old app had are created here.
!macro NSIS_HOOK_POSTINSTALL
  ${If} $FormerStartMenu = 1
    CreateShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  ${EndIf}
  ${If} $FormerDesktop = 1
    CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    !insertmacro SetLnkAppUserModelId "$DESKTOP\${PRODUCTNAME}.lnk"
  ${EndIf}
!macroend
