; The app was called "fazer.ai reader" up to 0.3.2. Tauri's NSIS template keys
; the install folder, the uninstall entry and the shortcuts on the product
; name, so an update from one of those versions would install a second app next
; to the old one. These hooks uninstall the old one first and bring back the
; shortcuts it had. The old uninstaller keeps the app data when it is silent.

!define FORMER_PRODUCTNAME "fazer.ai reader"

Var FormerDir
Var FormerStartMenu
Var FormerDesktop
Var FormerTries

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
    ExecWait '"$FormerDir\uninstall.exe" /S _?=$FormerDir'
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
